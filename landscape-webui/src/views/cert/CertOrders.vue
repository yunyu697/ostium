<script lang="ts" setup>
import ListTable from "@/components/common/ListTable.vue";
import DetailDrawer from "@/components/common/DetailDrawer.vue";
import type { ListColumn } from "@/components/common/listTable";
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
import { ref, onMounted, onUnmounted, computed, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useDialog, useMessage } from "naive-ui";
import CertOrderEditModal from "@/components/cert/order/CertOrderEditModal.vue";
import CertInfoModal from "@/components/cert/order/CertInfoModal.vue";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useQueryState } from "@/composables/useQueryState";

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
const status_filter = useQueryState<string>("status", "all", [
  "all",
  "valid",
  "processing",
  "pending",
  "expired",
  "invalid",
]);

/* N19：段头状态 chip（定稿 T2 段头形态）。计数取入库全量，不跟搜索走 ——
 * 搜索是缩小范围，不是改口径；chip 上的数必须与页面外面看到的读数条自洽。 */
const status_chips = computed(() => {
  const n = (s: string) =>
    items.value.filter((row) => (row.status ?? "") === s).length;
  return [
    { key: "all", label: t("common.all"), n: items.value.length },
    { key: "valid", label: t("cert.status_valid"), n: n("valid") },
    {
      key: "processing",
      label: t("cert.status_processing"),
      n: n("processing"),
    },
    { key: "pending", label: t("cert.status_pending"), n: n("pending") },
    { key: "expired", label: t("cert.status_expired"), n: n("expired") },
    { key: "invalid", label: t("cert.status_invalid"), n: n("invalid") },
  ];
});

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  return items.value.filter((row) => {
    if (status_filter.value !== "all") {
      if ((row.status ?? "") !== status_filter.value) return false;
    }
    if (!q) return true;
    return [row.name, ...(row.domains ?? [])]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(q);
  });
});

/* N19：选中即出 420 抽屉（C23）。再点同一行收回；未选中时抽屉不渲染，
 * 主区吃满，不占位。抽屉只读行内已有字段，不发额外请求。 */
const selected_id = ref<string | null>(null);
const selected_row = computed(
  () => items.value.find((row) => String(row.id) === selected_id.value) ?? null,
);
function toggle_select(key: string) {
  selected_id.value = selected_id.value === key ? null : key;
}
function tone_of(row: CertConfig): "ok" | "warn" | "bad" | "off" {
  const cls = status_class(row);
  if (cls === "is-bad") return "bad";
  if (cls === "is-warn") return "warn";
  if (cls === "is-off") return "off";
  return "ok";
}
/* 证书类型：t 是判别字段，取值 acme / generated / manual（不是 self_signed）。 */
function cert_type_label(row: CertConfig): string {
  const kind = row.cert_type?.t;
  if (kind === "acme") return t("cert.type_acme");
  if (kind === "manual") return t("cert.type_manual");
  if (kind === "generated") return t("cert.type_generated");
  return t("common.unknown");
}
function acme_account_of(row: CertConfig): string {
  const id = row.cert_type?.t === "acme" ? row.cert_type.account_id : "";
  return frontEndStore.MASK_INFO(id ?? "") || t("common.not_configured");
}

/* 域名列：主域名一行 + 「+N 个域」，悬停给全量（悬停是唯一能看到全部域名的地方） */
function domain_primary(row: CertConfig): string {
  const list = (row.domains ?? []).map((d) => frontEndStore.MASK_INFO(d));
  return list[0] ?? frontEndStore.MASK_INFO(row.name ?? "");
}

function domain_all(row: CertConfig): string {
  const list = (row.domains ?? []).map((d) => frontEndStore.MASK_INFO(d));
  return list.length
    ? list.join("\n")
    : frontEndStore.MASK_INFO(row.name ?? "");
}

function domain_more(row: CertConfig): number {
  return Math.max(0, (row.domains ?? []).length - 1);
} /* 状态与剩余都只用色点 + 文本（C9 颜色只承担状态），胶囊一个不放：
 * 一页里两种胶囊（剩余天数 + 状态）会把右侧变成一片色块。 */
function status_class(row: CertConfig): string {
  const type = status_type(row.status);
  if (type === "error") return "is-bad";
  if (type === "warning") return "is-warn";
  if (type === "success") return "";
  return "is-off";
}

function remaining_class(row: CertConfig): string {
  const kind = remaining_kind(row);
  if (kind === "expired") return "is-bad";
  if (kind === "days") return remaining_days(row) <= 14 ? "is-warn" : "";
  return "is-off";
}

/* 剩余寿命条：只有签发与到期都是真实日期、且到期日在 2100 前才画。
   自签兜底那种 1975→2126 的跨度画出来就是满格，没有信息量，直接不画。 */
function life_span(row: CertConfig): { pct: number } | null {
  const from = to_ms(row.issued_at);
  const to = to_ms(row.expires_at);
  if (!from || !to || to <= from) return null;
  if (new Date(to).getFullYear() > 2100) return null;
  const left = Math.max(0, to - now_ms.value);
  return {
    pct: Math.max(0, Math.min(100, Math.round((left / (to - from)) * 100))),
  };
}
const sel_life = computed(() =>
  selected_row.value ? life_span(selected_row.value) : null,
);

/* 状态文案：只有 zh/en 里真有的 key 才拼，其余落到「未知」（§7-6：不许印 key）。 */
function status_label(row: CertConfig): string {
  const known = [
    "valid",
    "invalid",
    "expired",
    "pending",
    "processing",
    "ready",
    "revoked",
    "cancelled",
  ];
  const s = row.status ?? "";
  return known.includes(s) ? t(`cert.status_${s}`) : t("common.unknown");
}

/* T2 清单（N18d）：证书 6 列 row100。主域名 + 「+N 个域」两行，
 * 行内动作从两个 secondary 按钮收成「查看 / 更多」文字链。 */
const list_cols = computed<ListColumn[]>(() => [
  { key: "domains", label: t("cert.cert_domains"), w: "minmax(0,1.7fr)" },
  // 抽屉一出，表的可用宽从 1600 掉到 1168（1440 档只剩 780）：
  // 签发与到期在抽屉里已经给全，表继续占两列只会把域名挤成「ostium.examp-」。
  // 所以选中态只留判定列，让域名拿到它需要的宽。
  ...(selected_id.value
    ? []
    : [
        { key: "issued", label: t("cert.cert_issued_at"), w: "126px" },
        { key: "expires", label: t("cert.cert_expires"), w: "126px" },
      ]),
  { key: "remaining", label: t("cert.cert_remaining"), w: "116px" },
  { key: "status", label: t("cert.cert_status"), w: "132px" },
  { key: "ops", label: t("common.actions"), w: "160px", align: "right" },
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
        <n-button type="primary" @click="open_edit(null)">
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

    <div class="pg-sec pg-sec--list">
      <div class="pg-sec__head">
        {{ t("cert.section_certs") }}
        <span class="pg-note">{{
          t("cert.count_note", { n: filtered.length })
        }}</span>
        <div class="list-chips" role="tablist">
          <button
            v-for="c in status_chips"
            :key="c.key"
            class="list-chip"
            :class="{ 'is-on': status_filter === c.key }"
            role="tab"
            :aria-selected="status_filter === c.key"
            @click="status_filter = c.key"
          >
            {{ c.label }}<span class="list-chip__n">{{ c.n }}</span>
          </button>
        </div>
        <n-input
          v-model:value="query"
          size="small"
          clearable
          class="pg-search cert-sec-search"
          :placeholder="t('cert.search_ph')"
        />
      </div>

      <div class="pg-list-body">
        <ListTable
          class="list-grow"
          :cols="list_cols"
          :rows="filtered"
          density="row100"
          :selected="selected_id"
          :row-key="(row: CertConfig) => String(row.id)"
          :loading="loading"
          :empty-title="
            load_error ? t('common.load_error') : t('cert.cert_empty')
          "
          :empty-hint="load_error ? '' : t('cert.cert_empty_hint')"
          @select="toggle_select"
        >
          <template #cell-domains="{ row }">
            <div class="cert-domain">
              <span class="cert-domain-name" :title="domain_all(row)">{{
                domain_primary(row)
              }}</span>
              <span v-if="domain_more(row)" class="cert-domain-sub">{{
                t("cert.cert_domains_more", { n: domain_more(row) })
              }}</span>
            </div>
          </template>

          <template #cell-issued="{ row }">
            {{ format_date(row.issued_at) }}
          </template>

          <template #cell-expires="{ row }">
            {{ format_date(row.expires_at) }}
          </template>

          <template #cell-remaining="{ row }">
            <span class="list-st" :class="remaining_class(row)">{{
              remaining_text(row)
            }}</span>
          </template>

          <template #cell-status="{ row }">
            <n-tooltip
              v-if="row.status === 'processing' && task_progress.get(row.id!)"
              trigger="hover"
            >
              <template #trigger>
                <span class="list-st" :class="status_class(row)">{{
                  t(`cert.status_${row.status}`)
                }}</span>
              </template>
              {{ phase_label(task_progress.get(row.id!)!) }}
            </n-tooltip>
            <span v-else class="list-st" :class="status_class(row)">{{
              t(`cert.status_${row.status}`)
            }}</span>
          </template>

          <template #cell-ops="{ row }">
            <div class="cert-row-acts">
              <button class="list-act" @click.stop="open_info(row)">
                {{ t("cert.action_view") }}
              </button>
              <n-dropdown
                trigger="click"
                :options="action_options(row)"
                :disabled="loading_ids.has(row.id!)"
                @select="(key: string) => on_action(row, key)"
              >
                <button
                  class="list-act is-muted"
                  :disabled="loading_ids.has(row.id!)"
                >
                  {{ t("cert.action_more") }}
                </button>
              </n-dropdown>
            </div>
          </template>
        </ListTable>

        <!-- N19：选中行的上下文抽屉（C23）。栏头 56 / 中段自滚 / 底栏 60。 -->
        <DetailDrawer
          v-if="selected_row"
          open
          :title="domain_primary(selected_row)"
          :sub="cert_type_label(selected_row)"
          :tone="tone_of(selected_row)"
          :state="status_label(selected_row)"
          @close="selected_id = null"
        >
          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_ident") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("cert.cert_domains") }}</span>
              <span class="list-drawer__v cert-drawer-domains">{{
                domain_all(selected_row)
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("cert.cert_type") }}</span>
              <span class="list-drawer__v">{{
                cert_type_label(selected_row)
              }}</span>
            </div>
          </div>

          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_life") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("cert.cert_issued_at") }}</span>
              <span class="list-drawer__v">{{
                format_date(selected_row.issued_at)
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("cert.cert_expires") }}</span>
              <span class="list-drawer__v">{{
                format_date(selected_row.expires_at)
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("cert.cert_remaining") }}</span>
              <span
                class="list-drawer__v list-st"
                :class="remaining_class(selected_row)"
                >{{ remaining_text(selected_row) }}</span
              >
            </div>
            <div
              v-if="sel_life"
              class="cert-dw-life"
              :class="remaining_class(selected_row)"
            >
              <i :style="{ width: Math.max(sel_life?.pct ?? 0, 1.5) + '%' }" />
            </div>
          </div>

          <div v-if="is_acme(selected_row)" class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_renew") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("cert.acme_account") }}</span>
              <span class="list-drawer__v">{{
                acme_account_of(selected_row)
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("cert.acme_auto_renew")
              }}</span>
              <span class="list-drawer__v">{{
                is_auto_renew(selected_row)
                  ? t("common.enable")
                  : t("common.disabled")
              }}</span>
            </div>
            <div v-if="is_auto_renew(selected_row)" class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("cert.acme_renew_before_days")
              }}</span>
              <span class="list-drawer__v">{{
                renew_before_days(selected_row) ?? "—"
              }}</span>
            </div>
          </div>

          <template #footer>
            <button class="list-act" @click="open_info(selected_row)">
              {{ t("cert.cert_info_title") }}
            </button>
            <button class="list-act is-muted" @click="selected_id = null">
              {{ t("common.close") }}
            </button>
          </template>
        </DetailDrawer>
      </div>
    </div>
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
/* N18d：清单段。域名列两行，动作列右对齐；搜索框锁 220（flex 段头里会被压） */
/* N19：抽屉里的剩余寿命条。色跟剩余口径走（warn 橙 / bad 红 / off 灰）。 */

/* 抽屉里的域名必须一行一个：多域折成「a / b / c」会断在中途，读起来像拼错。 */
.cert-drawer-domains {
  white-space: pre-line;
}

.cert-dw-life {
  margin: 4px 0 10px;
  height: 6px;
  border-radius: 999px;
  background: var(--v0-line2, #f1f4f8);
  overflow: hidden;
}
.cert-dw-life > i {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--v0-acc, #2563eb);
}
.cert-dw-life.is-warn > i {
  background: var(--v0-warn, #b45309);
}
.cert-dw-life.is-bad > i {
  background: var(--v0-bad, #b91c1c);
}
.cert-dw-life.is-off > i {
  background: var(--v0-idle, #b9c2ce);
}

.cert-sec-search {
  margin-left: auto;
  flex: 0 0 220px;
  width: 220px;
}

.cert-domain {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.cert-domain-sub {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
}

.cert-row-acts {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
  white-space: nowrap;
}

:deep(.cert-domain) {
  display: flex;
  flex-direction: column;
  gap: 3px;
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
