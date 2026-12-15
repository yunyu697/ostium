<script lang="ts" setup>
import ResponsiveDataTable from "@/components/common/ResponsiveDataTable.vue";
import {
  deactivate_cert_account_api,
  delete_cert_account,
  get_cert_accounts,
  register_cert_account,
  verify_cert_account,
} from "@/api/cert/account";
import type { CertAccountConfig } from "@landscape-router/types/api/schemas";
import { computed, h, onMounted, ref } from "vue";
import {
  NTag,
  NButton,
  NDropdown,
  NTooltip,
  useDialog,
  useMessage,
  type DataTableColumns,
} from "naive-ui";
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

const columns = computed<DataTableColumns<CertAccountConfig>>(() => [
  {
    title: t("cert.account_table_name"),
    key: "name",
    width: 185,
    render: (row) =>
      h("span", { class: "account-name" }, frontEndStore.MASK_INFO(row.name)),
  },
  {
    title: t("cert.account_table_email"),
    key: "email",
    width: 165,
    render: (row) =>
      h(
        "span",
        { class: "account-sub" },
        frontEndStore.MASK_INFO(row.email) || "—",
      ),
  },
  {
    title: t("cert.account_table_directory"),
    key: "directory",
    width: 145,
    render: (row) => {
      const label = h("span", null, directory_label(row));
      if (!row.use_staging) return label;
      return h("div", { class: "account-directory" }, [
        label,
        h(NTag, { size: "tiny", type: "warning", bordered: false }, () =>
          t("cert.account_staging_tag"),
        ),
      ]);
    },
  },
  {
    title: t("cert.account_table_key"),
    key: "key",
    width: 120,
    render: (row) =>
      h(
        "span",
        { class: "account-key" },
        row.status === "registered" ? t("cert.key_ecdsa_p256") : "—",
      ),
  },
  {
    title: t("cert.account_table_status"),
    key: "status",
    width: 100,
    render: (row) => {
      const tag = h(
        NTag,
        { size: "small", type: status_type(row.status), bordered: false },
        () => status_label(row.status),
      );
      if (!row.status_message) return tag;
      return h(
        NTooltip,
        { trigger: "hover" },
        {
          trigger: () => tag,
          default: () => row.status_message,
        },
      );
    },
  },
  {
    title: t("common.actions"),
    key: "actions",
    width: 145,
    render: (row) => {
      const buttons: any[] = [];
      if (row.status === "unregistered" || row.status === "error") {
        buttons.push(
          h(
            NButton,
            {
              size: "tiny",
              text: true,
              type: "primary",
              loading: is_busy(row.id),
              onClick: () => run_row_action(row, "register"),
            },
            () => t("cert.action_register"),
          ),
        );
      } else if (row.status === "registered") {
        buttons.push(
          h(
            NButton,
            {
              size: "tiny",
              text: true,
              type: "primary",
              loading: is_busy(row.id),
              onClick: () => run_row_action(row, "verify"),
            },
            () => t("cert.action_verify"),
          ),
        );
      }
      buttons.push(
        h(
          NDropdown,
          {
            trigger: "click",
            options: action_options(row),
            disabled: is_busy(row.id),
            onSelect: (key: string) => on_action_select(key, row),
          },
          {
            default: () =>
              h(
                NButton,
                {
                  size: "tiny",
                  text: true,
                  style: buttons.length > 0 ? "margin-left: 10px" : "",
                },
                () => t("cert.account_more"),
              ),
          },
        ),
      );
      return h("div", { class: "account-actions" }, buttons);
    },
  },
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

    <div class="pg-sec">
      <div class="pg-sec__head">
        {{ t("cert.account_section") }}
        <span class="pg-note">{{
          t("cert.account_count_note", { n: items.length })
        }}</span>
      </div>
      <div class="table-scroll">
        <n-spin :show="loading" :description="t('common.loading')">
          <div v-if="load_error && !loading" class="list-loading-placeholder">
            <n-empty :description="t('common.load_error')" />
          </div>
          <ResponsiveDataTable
            v-else-if="!loading || items.length > 0"
            :columns="columns"
            :data="items"
            :bordered="false"
            :single-line="true"
            size="small"
            :scroll-x="860"
          >
            <template #empty>
              <n-empty
                size="small"
                class="table-empty"
                :description="t('cert.no_accounts')"
              >
                <template #extra>
                  <div class="hig-empty-hint">
                    {{ t("cert.no_accounts_hint") }}
                  </div>
                </template>
              </n-empty>
            </template>
          </ResponsiveDataTable>
          <div v-else class="list-loading-placeholder" />
        </n-spin>
      </div>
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

:deep(.account-actions) {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
}
</style>
