<script lang="ts" setup>
import ResponsiveDataTable from "@/components/common/ResponsiveDataTable.vue";
import {
  delete_dns_provider_profile,
  get_dns_provider_profiles,
  push_dns_provider_profile,
  validate_dns_provider_profile_credentials,
} from "@/api/domain/provider_profile";
import type {
  DnsProviderCredentialCheckRequest,
  DnsProviderConfig,
  DnsProviderProfile,
} from "@landscape-router/types/api/schemas";
import { computed, h, onMounted, ref } from "vue";
import {
  NButton,
  NInput,
  NPopconfirm,
  NTag,
  useMessage,
  type DataTableColumns,
} from "naive-ui";
import { useFetchIntervalStore } from "@/stores/fetch_interval";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const message = useMessage();
const fetchIntervalStore = useFetchIntervalStore();
const items = ref<DnsProviderProfile[]>([]);
const loading = ref(true);
const load_error = ref(false);
const showModal = ref(false);
const saving = ref(false);
const validating = ref(false);
const validatingIds = ref<Set<string>>(new Set());
const validationState = ref<Record<string, "ok" | "fail">>({});
const editingId = ref<string | null>(null);
const formRef = ref();
const form = ref<DnsProviderProfile>({
  name: "",
  provider_config: { cloudflare: { api_token: "" } },
  ddns_default_ttl: defaultDdnsTtlForProvider("cloudflare"),
  remark: "",
});
const providerType = ref("cloudflare");

const providerOptions = [
  { label: "Cloudflare", value: "cloudflare" },
  { label: "Aliyun", value: "aliyun" },
  { label: "Tencent", value: "tencent" },
  { label: "AWS Route53", value: "aws" },
  { label: "Google Cloud DNS", value: "google" },
];

function defaultDdnsTtlForProvider(type: string): number {
  switch (type) {
    case "aliyun":
      return 600;
    case "tencent":
      return 600;
    default:
      return 120;
  }
}

const rules = {
  name: {
    required: true,
    message: () => t("dns_provider.profile_name_required"),
    trigger: ["input", "blur"],
  },
};

function getProviderType(config?: DnsProviderConfig): string {
  if (!config) {
    return "cloudflare";
  }
  if (typeof config === "string") {
    return config;
  }
  const keys = Object.keys(config);
  return keys[0] ?? "cloudflare";
}

function providerObject(config?: DnsProviderConfig): any {
  return typeof config === "object" && config ? config : {};
}

function isCredentialComplete(row: DnsProviderProfile): boolean {
  const type = getProviderType(row.provider_config);
  const cfg = providerObject(row.provider_config);
  switch (type) {
    case "cloudflare":
      return !!cfg.cloudflare?.api_token;
    case "aliyun":
      return !!cfg.aliyun?.access_key_id && !!cfg.aliyun?.access_key_secret;
    case "tencent":
      return !!cfg.tencent?.secret_id && !!cfg.tencent?.secret_key;
    case "aws":
      return (
        !!cfg.aws?.access_key_id &&
        !!cfg.aws?.secret_access_key &&
        !!cfg.aws?.region
      );
    case "google":
      return !!cfg.google?.service_account_json;
    case "manual":
      return false;
    default:
      return false;
  }
}

function credentialHint(row: DnsProviderProfile): string {
  const type = getProviderType(row.provider_config);
  if (type === "manual") {
    return t("dns_provider.credential_manual");
  }
  if (!isCredentialComplete(row)) {
    return t("dns_provider.credential_empty");
  }
  switch (type) {
    case "cloudflare":
      return "Token ••••";
    case "aliyun":
      return "AKID ••••";
    case "tencent":
      return "SecretId ••••";
    case "aws":
      return "AKIA ••••";
    case "google":
      return "JSON ••••";
    default:
      return "••••";
  }
}

function buildProviderConfig(
  type: string,
  current?: DnsProviderConfig,
): DnsProviderConfig {
  const currentObj = providerObject(current);
  switch (type) {
    case "cloudflare":
      return {
        cloudflare: {
          api_token: currentObj.cloudflare?.api_token ?? "",
        },
      };
    case "aliyun":
      return {
        aliyun: {
          access_key_id: currentObj.aliyun?.access_key_id ?? "",
          access_key_secret: currentObj.aliyun?.access_key_secret ?? "",
        },
      };
    case "tencent":
      return {
        tencent: {
          secret_id: currentObj.tencent?.secret_id ?? "",
          secret_key: currentObj.tencent?.secret_key ?? "",
        },
      };
    case "aws":
      return {
        aws: {
          access_key_id: currentObj.aws?.access_key_id ?? "",
          secret_access_key: currentObj.aws?.secret_access_key ?? "",
          region: currentObj.aws?.region ?? "us-east-1",
        },
      };
    case "google":
      return {
        google: {
          service_account_json: currentObj.google?.service_account_json ?? "",
        },
      };
    default:
      return {
        cloudflare: {
          api_token: currentObj.cloudflare?.api_token ?? "",
        },
      };
  }
}

function setProviderType(type: string) {
  const previousType = providerType.value;
  providerType.value = type;
  form.value.provider_config = buildProviderConfig(
    type,
    form.value.provider_config,
  );

  const previousDefaultTtl = defaultDdnsTtlForProvider(previousType);
  if (
    form.value.ddns_default_ttl == null ||
    form.value.ddns_default_ttl === previousDefaultTtl
  ) {
    form.value.ddns_default_ttl = defaultDdnsTtlForProvider(type);
  }
}

function providerLabel(config?: DnsProviderConfig) {
  const type = getProviderType(config);
  if (type === "manual") {
    return t("dns_provider.provider_manual");
  }
  return providerOptions.find((item) => item.value === type)?.label ?? type;
}

function resetForm(item?: DnsProviderProfile) {
  form.value = item
    ? {
        ...item,
        remark: item.remark ?? "",
        ddns_default_ttl:
          item.ddns_default_ttl ??
          defaultDdnsTtlForProvider(getProviderType(item.provider_config)),
      }
    : {
        name: "",
        provider_config: { cloudflare: { api_token: "" } },
        ddns_default_ttl: defaultDdnsTtlForProvider("cloudflare"),
        remark: "",
      };
  editingId.value = item?.id ?? null;
  providerType.value = getProviderType(form.value.provider_config);
}

async function refresh() {
  loading.value = true;
  load_error.value = false;
  try {
    items.value = await get_dns_provider_profiles();
    validationState.value = {};
    fetchIntervalStore.last_update = Date.now();
  } catch {
    items.value = [];
    load_error.value = true;
  } finally {
    loading.value = false;
  }
}

async function save() {
  await formRef.value?.validate();
  saving.value = true;
  try {
    await push_dns_provider_profile({
      ...form.value,
      id: editingId.value ?? undefined,
      provider_config:
        form.value.provider_config ?? buildProviderConfig(providerType.value),
      ddns_default_ttl: form.value.ddns_default_ttl || undefined,
      remark: form.value.remark || undefined,
    });
    showModal.value = false;
    await refresh();
  } catch (error: any) {
    message.error(error?.message || t("dns_provider.save_failed"));
  } finally {
    saving.value = false;
  }
}

async function remove(id: string) {
  try {
    await delete_dns_provider_profile(id);
    await refresh();
  } catch (error: any) {
    message.error(error?.message || t("dns_provider.delete_failed"));
  }
}

const query = ref("");
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) {
    return items.value;
  }
  return items.value.filter((row) =>
    [
      row.name,
      row.remark,
      providerLabel(row.provider_config),
      credentialHint(row),
    ]
      .filter((part) => part !== undefined && part !== null)
      .join(" ")
      .toLowerCase()
      .includes(q),
  );
});

const stats = computed(() => {
  const list = items.value;
  const total = list.length;
  const complete = list.filter(isCredentialComplete).length;
  const providers = [
    ...new Set(list.map((row) => providerLabel(row.provider_config))),
  ];
  const providerSummary =
    providers.length === 0
      ? t("dns_provider.stat_total_empty")
      : providers.slice(0, 2).join(" · ") +
        (providers.length > 2 ? ` +${providers.length - 2}` : "");
  const ttlValues = [
    ...new Set(list.map((row) => row.ddns_default_ttl ?? 120)),
  ].sort((a, b) => a - b);
  const ttlText = ttlValues.length ? ttlValues.join(" / ") : "—";
  return {
    total,
    complete,
    providerSummary,
    ttlText,
    ttlCount: ttlValues.length,
    remark: list.filter((row) => (row.remark ?? "").trim().length > 0).length,
  };
});

function statusOf(row: DnsProviderProfile) {
  const type = getProviderType(row.provider_config);
  if (type === "manual") {
    return { label: t("dns_provider.status_manual"), type: "default" as const };
  }
  if (!isCredentialComplete(row)) {
    return {
      label: t("dns_provider.status_missing"),
      type: "warning" as const,
    };
  }
  const state = row.id ? validationState.value[row.id] : undefined;
  if (state === "ok") {
    return {
      label: t("dns_provider.status_verified"),
      type: "success" as const,
    };
  }
  if (state === "fail") {
    return {
      label: t("dns_provider.status_invalid"),
      type: "warning" as const,
    };
  }
  return {
    label: t("dns_provider.status_configured"),
    type: "success" as const,
  };
}

async function validateCredentials() {
  validating.value = true;
  try {
    await runProviderValidation(
      form.value.provider_config ??
        buildProviderConfig(providerType.value, form.value.provider_config),
    );
    if (editingId.value) {
      validationState.value = {
        ...validationState.value,
        [editingId.value]: "ok",
      };
    }
  } catch (error: any) {
    if (editingId.value) {
      validationState.value = {
        ...validationState.value,
        [editingId.value]: "fail",
      };
    }
    message.error(
      error?.message || t("dns_provider.provider_validation_failed"),
    );
  } finally {
    validating.value = false;
  }
}

async function runProviderValidation(providerConfig: DnsProviderConfig) {
  const result = await validate_dns_provider_profile_credentials({
    provider_config: providerConfig,
  } as DnsProviderCredentialCheckRequest);
  message.success(result.message);
}

async function validateRowCredentials(row: DnsProviderProfile) {
  if (!row.id) return;
  const id = row.id;
  validatingIds.value.add(id);
  try {
    await runProviderValidation(
      row.provider_config ??
        buildProviderConfig(
          getProviderType(row.provider_config),
          row.provider_config,
        ),
    );
    validationState.value = { ...validationState.value, [id]: "ok" };
  } catch (error: any) {
    validationState.value = { ...validationState.value, [id]: "fail" };
    message.error(
      error?.message || t("dns_provider.provider_validation_failed"),
    );
  } finally {
    validatingIds.value.delete(id);
  }
}

const columns = computed<DataTableColumns<DnsProviderProfile>>(() => [
  {
    title: t("dns_provider.table_name"),
    key: "name",
    minWidth: 180,
    render: (row) =>
      h("div", [
        h("div", row.name),
        row.remark ? h("span", { class: "pg-note" }, row.remark) : null,
      ]),
  },
  {
    title: t("dns_provider.table_type"),
    key: "provider_config",
    width: 150,
    render: (row) => providerLabel(row.provider_config),
  },
  {
    title: t("dns_provider.table_credential"),
    key: "credential",
    width: 150,
    render: (row) =>
      h(
        "span",
        {
          style:
            "font-family: var(--font-mono);font-size:12px;color:var(--hig-text2)",
        },
        credentialHint(row),
      ),
  },
  {
    title: t("dns_provider.table_status"),
    key: "status",
    width: 110,
    render: (row) => {
      const status = statusOf(row);
      return h(
        NTag,
        {
          size: "small",
          bordered: false,
          type: status.type,
        },
        () => [
          h("span", {
            style: `display:inline-block;width:5px;height:5px;border-radius:50%;background:${
              status.type === "success"
                ? "#18a058"
                : status.type === "warning"
                  ? "#f0a020"
                  : "#909399"
            };margin-right:6px;vertical-align:1px`,
          }),
          status.label,
        ],
      );
    },
  },
  {
    title: t("dns_provider.table_actions"),
    key: "actions",
    width: 230,
    render: (row) => [
      h(
        NButton,
        {
          size: "small",
          text: true,
          type: "primary",
          loading: row.id ? validatingIds.value.has(row.id) : false,
          onClick: () => validateRowCredentials(row),
        },
        () => t("cert.action_verify"),
      ),
      h(
        NButton,
        {
          size: "small",
          text: true,
          style: "margin-left: 12px",
          onClick: () => {
            resetForm(row);
            showModal.value = true;
          },
        },
        () => t("common.edit"),
      ),
      h(
        NPopconfirm,
        { onPositiveClick: () => remove(row.id!) },
        {
          trigger: () =>
            h(
              NButton,
              {
                size: "small",
                text: true,
                type: "error",
                style: "margin-left: 12px",
              },
              () => t("common.delete"),
            ),
          default: () => t("common.confirm_delete"),
        },
      ),
    ],
  },
]);

onMounted(refresh);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("dns_provider.provider_profiles") }}</h1>
        <div class="pg-lede">{{ t("dns_provider.page_lede") }}</div>
      </div>
      <PageFresh hide-action />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button size="small" :loading="loading" @click="refresh">{{
          t("common.refresh")
        }}</n-button>
        <n-button
          size="small"
          type="primary"
          @click="
            resetForm();
            showModal = true;
          "
          >{{ t("common.create") }}</n-button
        >
      </div>
    </div>

    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="prim">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M4 6h16v12H4z" />
              <path d="M4 11h16M9 11v7" />
            </svg>
          </span>
          <span class="k">{{ t("dns_provider.stat_total") }}</span>
        </div>
        <div class="v">{{ stats.total }}</div>
        <div class="f">{{ stats.providerSummary }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="ok">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="8" cy="15" r="3" />
              <path d="M11 13l7-7M16 6l2 2M14 8l2 2" />
            </svg>
          </span>
          <span class="k">{{ t("dns_provider.stat_cred") }}</span>
        </div>
        <div class="v">{{ stats.complete }}</div>
        <div class="f">
          {{ t("dns_provider.stat_cred_note", { n: stats.total }) }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9" />
              <path d="M12 7v5l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("dns_provider.stat_ttl") }}</span>
        </div>
        <div class="v" :class="{ 'is-text': stats.ttlText.length > 3 }">
          {{ stats.ttlText
          }}<span v-if="stats.ttlCount > 0" class="u">{{
            t("dns_provider.unit_second")
          }}</span>
        </div>
        <div class="f">
          {{
            stats.ttlCount
              ? t("dns_provider.stat_ttl_note", { n: stats.ttlCount })
              : t("dns_provider.stat_ttl_empty")
          }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico" data-tone="gray">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 5h14v14H5z" />
              <path d="M8 9h8M8 13h6" />
            </svg>
          </span>
          <span class="k">{{ t("dns_provider.stat_remark") }}</span>
        </div>
        <div class="v">{{ stats.remark }}</div>
        <div class="f">{{ t("dns_provider.stat_remark_note") }}</div>
      </div>
    </div>

    <n-card class="pg-card">
      <template #header>
        <span>
          {{ t("dns_provider.section_providers") }}
          <span class="pg-note">{{
            t("dns_provider.count_note", { n: filtered.length })
          }}</span>
        </span>
      </template>
      <template #header-extra>
        <n-input
          v-model:value="query"
          size="small"
          clearable
          class="pg-search"
          :placeholder="t('dns_provider.search_ph')"
        />
      </template>

      <div class="table-scroll">
        <n-spin :show="loading" :description="t('common.loading')">
          <div v-if="load_error" class="list-loading-placeholder">
            <n-empty :description="t('common.load_error')" />
          </div>
          <ResponsiveDataTable
            v-else-if="!loading || filtered.length > 0"
            :columns="columns"
            :data="filtered"
            :bordered="false"
            :single-line="true"
            size="small"
            :scroll-x="880"
          >
            <template #empty>
              <n-empty
                size="small"
                class="table-empty"
                :description="t('dns_provider.profile_empty')"
              />
            </template>
          </ResponsiveDataTable>
          <div v-else class="list-loading-placeholder" />
        </n-spin>
      </div>
    </n-card>

    <n-modal
      v-model:show="showModal"
      preset="card"
      style="width: min(640px, calc(100vw - 32px))"
      :title="
        editingId
          ? t('dns_provider.modal_title_edit')
          : t('dns_provider.modal_title_create')
      "
    >
      <n-form
        ref="formRef"
        :model="form"
        :rules="rules"
        label-placement="left"
        label-width="auto"
      >
        <n-form-item :label="t('dns_provider.profile_name')" path="name">
          <n-input v-model:value="form.name" />
        </n-form-item>
        <n-form-item :label="t('dns_provider.provider')">
          <n-select
            :value="providerType"
            :options="providerOptions"
            @update:value="setProviderType"
          />
        </n-form-item>

        <template
          v-if="
            providerType === 'cloudflare' &&
            typeof form.provider_config === 'object' &&
            'cloudflare' in form.provider_config
          "
        >
          <n-form-item label="API Token"
            ><n-input
              v-model:value="form.provider_config.cloudflare.api_token"
              type="password"
              show-password-on="click"
          /></n-form-item>
        </template>
        <template
          v-else-if="
            providerType === 'aliyun' &&
            typeof form.provider_config === 'object' &&
            'aliyun' in form.provider_config
          "
        >
          <n-form-item label="Access Key ID"
            ><n-input v-model:value="form.provider_config.aliyun.access_key_id"
          /></n-form-item>
          <n-form-item label="Access Key Secret"
            ><n-input
              v-model:value="form.provider_config.aliyun.access_key_secret"
              type="password"
              show-password-on="click"
          /></n-form-item>
        </template>
        <template
          v-else-if="
            providerType === 'tencent' &&
            typeof form.provider_config === 'object' &&
            'tencent' in form.provider_config
          "
        >
          <n-form-item label="Secret ID"
            ><n-input v-model:value="form.provider_config.tencent.secret_id"
          /></n-form-item>
          <n-form-item label="Secret Key"
            ><n-input
              v-model:value="form.provider_config.tencent.secret_key"
              type="password"
              show-password-on="click"
          /></n-form-item>
        </template>
        <template
          v-else-if="
            providerType === 'aws' &&
            typeof form.provider_config === 'object' &&
            'aws' in form.provider_config
          "
        >
          <n-form-item label="Access Key ID"
            ><n-input v-model:value="form.provider_config.aws.access_key_id"
          /></n-form-item>
          <n-form-item label="Secret Access Key"
            ><n-input
              v-model:value="form.provider_config.aws.secret_access_key"
              type="password"
              show-password-on="click"
          /></n-form-item>
          <n-form-item label="Region"
            ><n-input v-model:value="form.provider_config.aws.region"
          /></n-form-item>
        </template>
        <template
          v-else-if="
            providerType === 'google' &&
            typeof form.provider_config === 'object' &&
            'google' in form.provider_config
          "
        >
          <n-form-item label="Service Account JSON"
            ><n-input
              v-model:value="form.provider_config.google.service_account_json"
              type="textarea"
              :autosize="{ minRows: 5, maxRows: 10 }"
          /></n-form-item>
        </template>

        <n-form-item :label="t('dns_provider.ddns_default_ttl')">
          <n-input-number
            v-model:value="form.ddns_default_ttl"
            :min="1"
            :precision="0"
            style="width: 100%"
          />
        </n-form-item>

        <n-alert type="info" :show-icon="false" style="margin-bottom: 12px">
          {{ t("dns_provider.ddns_default_ttl_hint") }}
        </n-alert>

        <n-form-item :label="t('common.remark')">
          <n-input
            v-model:value="form.remark"
            type="textarea"
            :autosize="{ minRows: 2, maxRows: 4 }"
          />
        </n-form-item>
      </n-form>

      <template #footer>
        <n-flex justify="space-between">
          <n-flex :size="8">
            <n-button
              secondary
              :loading="validating"
              :disabled="saving"
              @click="validateCredentials"
            >
              {{ t("cert.action_verify") }}
            </n-button>
            <n-button @click="showModal = false">{{
              t("common.cancel")
            }}</n-button>
          </n-flex>
          <n-button type="primary" :loading="saving" @click="save">{{
            t("common.save")
          }}</n-button>
        </n-flex>
      </template>
    </n-modal>
  </div>
</template>

<style scoped>
.table-empty :deep(.n-empty__description) {
  max-width: 520px;
  margin: 0 auto;
}
</style>
