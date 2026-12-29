<script lang="ts" setup>
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  deactivate_cert_account_api,
  delete_cert_account,
  get_cert_accounts,
  register_cert_account,
  verify_cert_account,
} from "@/api/cert/account";
import type { CertAccountConfig } from "@landscape-router/types/api/schemas";
import { computed, onMounted, ref } from "vue";
import { useDialog, useMessage } from "naive-ui";
import { useI18n } from "vue-i18n";
import { useFetchIntervalStore } from "@/stores/fetch_interval";
import { useFrontEndStore } from "@/stores/front_end_config";

const items = ref<CertAccountConfig[]>([]);
const { t } = useI18n();
const message = useMessage();
const dialog = useDialog();
const fetchIntervalStore = useFetchIntervalStore();
const frontEndStore = useFrontEndStore();
const show_edit_modal = ref(false);
const editing_id = ref<string | null>(null);
const loading = ref(true);
const load_error = ref(false);
const busy_ids = ref<Set<string>>(new Set());

async function refresh() {
  loading.value = true;
  load_error.value = false;
  try {
    items.value = await get_cert_accounts();
    fetchIntervalStore.last_update = Date.now();
  } catch {
    items.value = [];
    load_error.value = true;
  } finally {
    loading.value = false;
  }
}

const stats = computed(() => {
  const list = items.value;
  const registered = list.filter((item) => item.status === "registered").length;
  const pending = list.length - registered;
  const last_update = list.reduce(
    (last, item) => Math.max(last, item.update_at ?? 0),
    0,
  );
  const providers = [
    ...new Set(list.map((item) => directory_label(item))),
  ].slice(0, 3);
  return {
    total: list.length,
    pending,
    last_update,
    providers,
    has_key: registered > 0,
  };
});

function provider_label(config?: CertAccountConfig["provider_config"]) {
  if (!config) return "-";
  if (typeof config === "string") {
    if (config === "lets_encrypt") return t("cert.provider_lets_encrypt");
    return config;
  }
  if (typeof config === "object") {
    if ("zero_ssl" in config) return t("cert.provider_zero_ssl");
    const keys = Object.keys(config);
    if (keys.length > 0) return keys[0];
  }
  return "-";
}

function directory_label(row: CertAccountConfig) {
  if (typeof row.provider_config === "string") {
    return row.provider_config === "lets_encrypt"
      ? row.use_staging
        ? t("cert.provider_lets_encrypt")
        : t("cert.account_directory_le_v2")
      : provider_label(row.provider_config);
  }
  return provider_label(row.provider_config);
}

function status_type(status?: string) {
  switch (status) {
    case "registered":
      return "success";
    case "registering":
      return "warning";
    case "error":
      return "error";
    default:
      return "default";
  }
}

function status_label(status?: string) {
  switch (status) {
    case "unregistered":
      return t("cert.status_unregistered");
    case "registering":
      return t("cert.status_registering");
    case "registered":
      return t("cert.status_registered");
    case "error":
      return t("cert.status_error");
    default:
      return status ?? "-";
  }
}

function format_timestamp(ms?: number | null) {
  if (!ms) return "—";
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

function is_busy(id?: string) {
  return id ? busy_ids.value.has(id) : false;
}

function set_busy(id: string, busy: boolean) {
  const next = new Set(busy_ids.value);
  if (busy) next.add(id);
  else next.delete(id);
  busy_ids.value = next;
}

function action_error(error: unknown) {
  if (typeof error === "string" && error) return error;
  if (error && typeof error === "object" && "message" in error) {
    const text = String((error as { message?: unknown }).message ?? "");
    if (text) return text;
  }
  return t("cert.account_action_failed");
}

async function run_row_action(
  row: CertAccountConfig,
  action: "register" | "verify" | "deactivate" | "delete",
) {
  const id = row.id;
  if (!id) return;
  set_busy(id, true);
  try {
    if (action === "register") await register_cert_account(id);
    else if (action === "verify") await verify_cert_account(id);
    else if (action === "deactivate") await deactivate_cert_account_api(id);
    else if (action === "delete") await delete_cert_account(id);
  } catch (error) {
    message.error(action_error(error));
  } finally {
    await refresh();
    set_busy(id, false);
  }
}

function confirm_deactivate(row: CertAccountConfig) {
  dialog.warning({
    title: t("cert.account_deactivate_title"),
    content: t("cert.confirm_deactivate"),
    positiveText: t("cert.action_deactivate"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => run_row_action(row, "deactivate"),
  });
}

function confirm_delete(row: CertAccountConfig) {
  dialog.warning({
    title: t("cert.account_delete_title"),
    content: t("common.confirm_delete"),
    positiveText: t("common.delete"),
    negativeText: t("common.cancel"),
    onPositiveClick: () => run_row_action(row, "delete"),
  });
}

function open_edit(row?: CertAccountConfig) {
  editing_id.value = row?.id ?? null;
  show_edit_modal.value = true;
}

function action_options(row: CertAccountConfig) {
  const options: Array<{
    label: string;
    key: string;
    disabled?: boolean;
    props?: Record<string, string>;
  }> = [];
  if (row.status === "registered") {
    options.push({ label: t("cert.action_deactivate"), key: "deactivate" });
  }
  if (row.status !== "registering") {
    options.push({ label: t("common.edit"), key: "edit" });
  }
  options.push({
    label: t("common.delete"),
    key: "delete",
    props: { style: "color: var(--error-color)" },
  });
  return options;
}

function on_action_select(key: string, row: CertAccountConfig) {
  if (key === "edit") open_edit(row);
  else if (key === "deactivate") confirm_deactivate(row);
  else if (key === "delete") confirm_delete(row);
}

/* T2 清单（N18c）：账号 5 列、行高档 100 —— 每行两层（账号名 + 邮箱），
 * 邮箱并进账号列当副行，不再单占一列（原 6 列里 email 独占 165 只装一个地址）。
 * 状态从胶囊换成色点 + 文字：一列胶囊会让整张表变成一片色块。 */
const list_cols = computed<ListColumn[]>(() => [
  { key: "account", label: t("cert.account_table_name"), w: "minmax(0,1.9fr)" },
  { key: "directory", label: t("cert.account_table_directory"), w: "220px" },
  { key: "key", label: t("cert.account_table_key"), w: "132px" },
  { key: "status", label: t("cert.account_table_status"), w: "112px" },
  { key: "ops", label: t("common.actions"), w: "180px", align: "right" },
]);

onMounted(async () => {
  await refresh();
});
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("cert.account_title") }}</h1>
        <div class="pg-lede">{{ t("cert.account_page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button type="primary" @click="open_edit()">{{
          t("cert.account_create")
        }}</n-button>
      </div>
    </div>

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="9" cy="8" r="3.2" />
              <path d="M3 19c0-3.2 2.7-5.4 6-5.4s6 2.2 6 5.4" />
              <path d="M17 9h5M17 12h4" />
            </svg>
          </span>
          <span class="k">{{ t("cert.account_stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">
          {{
            stats.total === 0
              ? t("cert.account_stat_total_empty")
              : stats.providers.join(" · ")
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="8" cy="15" r="3" />
              <path d="M10.5 12.5 20 3M15 8l2.5 2.5M18 5l2.5 2.5" />
            </svg>
          </span>
          <span class="k">{{ t("cert.account_stat_key") }}</span>
        </div>
        <div class="v account-stat-key">
          {{ stats.has_key ? t("cert.key_ecdsa_p256") : "—" }}
        </div>
        <div class="f">{{ t("cert.account_stat_key_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path d="M12 7v5l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("cert.account_stat_last_update") }}</span>
        </div>
        <div class="v account-stat-time">
          {{ format_timestamp(stats.last_update) }}
        </div>
        <div class="f">{{ t("cert.account_stat_last_update_note") }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path d="M12 7v6M12 16.5v.5" />
            </svg>
          </span>
          <span class="k">{{ t("cert.account_stat_pending") }}</span>
        </div>
        <div class="v">{{ stats.pending }}</div>
        <div class="f">{{ t("cert.account_stat_pending_note") }}</div>
      </div>
    </div>

    <div class="pg-sec pg-sec--list">
      <div class="pg-sec__head">
        {{ t("cert.account_section") }}
        <span class="pg-note">{{
          t("cert.account_count_note", { n: items.length })
        }}</span>
      </div>

      <ListTable
        class="list-grow"
        :cols="list_cols"
        :rows="items"
        density="row100"
        :row-key="(row: CertAccountConfig) => String(row.id)"
        :loading="loading"
        :empty-title="t('cert.no_accounts')"
        :empty-hint="t('cert.no_accounts_hint')"
      >
        <template #cell-account="{ row }">
          <div class="account-cell">
            <span class="account-name">{{
              frontEndStore.MASK_INFO(row.name)
            }}</span>
            <span class="account-sub">{{
              frontEndStore.MASK_INFO(row.email) || "—"
            }}</span>
          </div>
        </template>

        <template #cell-directory="{ row }">
          <span class="account-dir">{{ directory_label(row) }}</span>
          <n-tag
            v-if="row.use_staging"
            size="tiny"
            type="warning"
            :bordered="false"
            class="account-staging"
            >{{ t("cert.account_staging_tag") }}</n-tag
          >
        </template>

        <template #cell-key="{ row }">
          <span class="account-key">{{
            row.status === "registered" ? t("cert.key_ecdsa_p256") : "—"
          }}</span>
        </template>

        <template #cell-status="{ row }">
          <n-tooltip v-if="row.status_message" trigger="hover">
            <template #trigger>
              <span
                class="list-st"
                :class="{
                  'is-off': row.status === 'unregistered',
                  'is-warn': row.status === 'registering',
                  'is-bad': row.status === 'error',
                }"
                >{{ status_label(row.status) }}</span
              >
            </template>
            {{ row.status_message }}
          </n-tooltip>
          <span
            v-else
            class="list-st"
            :class="{
              'is-off': row.status === 'unregistered',
              'is-warn': row.status === 'registering',
              'is-bad': row.status === 'error',
            }"
            >{{ status_label(row.status) }}</span
          >
        </template>

        <template #cell-ops="{ row }">
          <div class="account-ops">
            <button
              v-if="row.status === 'unregistered' || row.status === 'error'"
              class="list-act"
              :disabled="is_busy(row.id)"
              @click.stop="run_row_action(row, 'register')"
            >
              {{ t("cert.action_register") }}
            </button>
            <button
              v-else-if="row.status === 'registered'"
              class="list-act"
              :disabled="is_busy(row.id)"
              @click.stop="run_row_action(row, 'verify')"
            >
              {{ t("cert.action_verify") }}
            </button>
            <n-dropdown
              trigger="click"
              :options="action_options(row)"
              :disabled="is_busy(row.id)"
              @select="(key: string) => on_action_select(key, row)"
            >
              <button class="list-act is-muted">
                {{ t("cert.account_more") }}
              </button>
            </n-dropdown>
          </div>
        </template>
      </ListTable>
    </div>
    <CertAccountEditModal
      :rule_id="editing_id"
      @refresh="refresh"
      v-model:show="show_edit_modal"
    />
  </div>
</template>

<style scoped>
/* 单元格由 render() 生成，VNode 挂的是 CellRender 的 scope，本组件
   scoped 选择器匹配不到，统一走 :deep()。 */
:deep(.account-name) {
  font-weight: 600;
}

:deep(.account-sub) {
  color: var(--text-color-3);
  font-family: var(--mono-font-family);
  font-size: 12px;
}

:deep(.account-directory) {
  display: flex;
  align-items: center;
  gap: 6px;
}

:deep(.account-key) {
  font-family: var(--mono-font-family);
  font-size: 12px;
  color: var(--text-color-2);
  white-space: nowrap;
}

.account-stat-key {
  font-size: 24px;
  font-family: var(--mono-font-family);
  white-space: nowrap;
}

.account-stat-time {
  font-size: 24px;
  font-family: var(--mono-font-family);
  white-space: nowrap;
}

@media (max-width: 520px) {
  .account-stat-key,
  .account-stat-time {
    font-size: 17px;
  }
}

/* T2 清单行内（这些类写在模板里，不走 :deep()） */
.account-cell {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.account-cell .account-name,
.account-cell .account-sub {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.account-dir {
  display: inline-block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: middle;
  margin-right: 6px;
}

.account-ops {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 16px;
}
</style>
