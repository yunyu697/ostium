<script lang="ts" setup>
import ListTable from "@/components/common/ListTable.vue";
import DetailDrawer from "@/components/common/DetailDrawer.vue";
import type { ListColumn } from "@/components/common/listTable";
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
import { useQueryState } from "@/composables/useQueryState";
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

/* N19：段头状态 chip + 选中即出的上下文抽屉。
 * 分组只有三支，跟 statusOf 的三色一致：已配置（success）/ 需处理（warning）/ 手动（default）。 */
type ProvGroup = "all" | "ok" | "warn" | "manual";
const filter_status = useQueryState<ProvGroup>("status", "all", [
  "all",
  "ok",
  "warn",
  "manual",
]);
const selected_id = ref<string | null>(null);

function prov_group(row: DnsProviderProfile): Exclude<ProvGroup, "all"> {
  const type = statusOf(row).type;
  if (type === "success") return "ok";
  if (type === "warning") return "warn";
  return "manual";
}

const status_chips = computed(() => {
  const counts: Record<Exclude<ProvGroup, "all">, number> = {
    ok: 0,
    warn: 0,
    manual: 0,
  };
  for (const row of items.value) counts[prov_group(row)] += 1;
  return [
    { key: "all" as ProvGroup, label: t("common.all"), n: items.value.length },
    {
      key: "ok" as ProvGroup,
      label: t("dns_provider.status_configured"),
      n: counts.ok,
    },
    {
      key: "warn" as ProvGroup,
      label: t("dns_provider.chip_attention"),
      n: counts.warn,
    },
    {
      key: "manual" as ProvGroup,
      label: t("dns_provider.status_manual"),
      n: counts.manual,
    },
  ];
});

const selected_row = computed(
  () => items.value.find((row) => String(row.id) === selected_id.value) ?? null,
);

function toggle_select(key: string) {
  selected_id.value = selected_id.value === key ? null : key;
}

const sel_tone = computed<"ok" | "warn" | "off">(() => {
  if (!selected_row.value) return "off";
  const type = statusOf(selected_row.value).type;
  if (type === "success") return "ok";
  if (type === "warning") return "warn";
  return "off";
});

const query = ref("");
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  const rows =
    filter_status.value === "all"
      ? items.value
      : items.value.filter((row) => prov_group(row) === filter_status.value);
  if (!q) {
    return rows;
  }
  return rows.filter((row) =>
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

/* T2 清单（N18d）：DNS 服务商 5 列 row100。名称带备注副行；
 * 状态从「NTag 胶囊 + 自绘圆点」改回统一 `.list-st` 色点。 */
function provider_status_class(row: DnsProviderProfile): string {
  const type = statusOf(row).type;
  if (type === "success") return "";
  if (type === "warning") return "is-warn";
  return "is-off";
}

const list_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("dns_provider.table_name"), w: "minmax(0,1.6fr)" },
  { key: "type", label: t("dns_provider.table_type"), w: "150px" },
  // 抽屉一出表的可用宽掉一档：凭据与状态抽屉里都给了，选中态不再占列。
  ...(selected_id.value
    ? []
    : [
        {
          key: "credential",
          label: t("dns_provider.table_credential"),
          w: "150px",
        },
        { key: "status", label: t("dns_provider.table_status"), w: "110px" },
      ]),
  {
    key: "ops",
    label: t("dns_provider.table_actions"),
    w: "230px",
    align: "right",
  },
]);

// 挂载点必须留在 script 里：换表时把这一段一起切掉，页面会永远停在「正在加载…」
onMounted(refresh);
</script>

<template>
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("dns_provider.provider_profiles") }}</h1>
        <div class="pg-lede">{{ t("dns_provider.page_lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button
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

    <div class="pg-sec pg-sec--list">
      <div class="pg-sec__head">
        {{ t("dns_provider.section_providers") }}
        <span class="pg-note">{{
          t("dns_provider.count_note", { n: filtered.length })
        }}</span>
        <div class="list-chips" role="tablist">
          <button
            v-for="c in status_chips"
            :key="c.key"
            class="list-chip"
            :class="{ 'is-on': filter_status === c.key }"
            role="tab"
            :aria-selected="filter_status === c.key"
            @click="filter_status = c.key"
          >
            {{ c.label }}<span class="list-chip__n">{{ c.n }}</span>
          </button>
        </div>
        <n-input
          v-model:value="query"
          size="small"
          clearable
          class="pg-search prov-sec-search"
          :placeholder="t('dns_provider.search_ph')"
        />
      </div>

      <div class="pg-list-body">
        <ListTable
          class="list-grow"
          :cols="list_cols"
          :rows="filtered"
          :selected="selected_id"
          density="row100"
          :row-key="(row: DnsProviderProfile) => String(row.id)"
          :loading="loading"
          :empty-title="
            load_error
              ? t('common.load_error')
              : t('dns_provider.profile_empty')
          "
          @select="toggle_select"
        >
          <template #cell-name="{ row }">
            <div class="prov-name">
              <span class="prov-name__main">{{ row.name }}</span>
              <span v-if="row.remark" class="prov-name__sub">{{
                row.remark
              }}</span>
            </div>
          </template>

          <template #cell-type="{ row }">
            {{ providerLabel(row.provider_config) }}
          </template>

          <template #cell-credential="{ row }">
            <span class="prov-cred">{{ credentialHint(row) }}</span>
          </template>

          <template #cell-status="{ row }">
            <span class="list-st" :class="provider_status_class(row)">{{
              statusOf(row).label
            }}</span>
          </template>

          <template #cell-ops="{ row }">
            <div class="prov-row-acts">
              <button
                class="list-act"
                :disabled="row.id ? validatingIds.has(row.id) : false"
                @click.stop="validateRowCredentials(row)"
              >
                {{ t("cert.action_verify") }}
              </button>
              <button
                class="list-act is-muted"
                @click.stop="
                  resetForm(row);
                  showModal = true;
                "
              >
                {{ t("common.edit") }}
              </button>
              <n-popconfirm @positive-click="() => remove(row.id!)">
                <template #trigger>
                  <button class="list-act is-danger">
                    {{ t("common.delete") }}
                  </button>
                </template>
                {{ t("common.confirm_delete") }}
              </n-popconfirm>
            </div>
          </template>
        </ListTable>

        <!-- N19：选中行的上下文抽屉（C23）。三段读数 + 底栏两动作。 -->
        <DetailDrawer
          v-if="selected_row"
          open
          :title="selected_row.name"
          :sub="providerLabel(selected_row.provider_config)"
          :tone="sel_tone"
          :state="statusOf(selected_row).label"
          @close="selected_id = null"
        >
          <div class="list-drawer__sec">
            <div class="list-drawer__sec__t">{{ t("common.sec_profile") }}</div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("common.name") }}</span>
              <span class="list-drawer__v">{{ selected_row.name }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns_provider.provider")
              }}</span>
              <span class="list-drawer__v">{{
                providerLabel(selected_row.provider_config)
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{ t("common.remark") }}</span>
              <span class="list-drawer__v">{{
                selected_row.remark || t("common.not_configured")
              }}</span>
            </div>
          </div>

          <div class="list-drawer__sec">
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns_provider.table_credential")
              }}</span>
              <span class="list-drawer__v prov-cred">{{
                credentialHint(selected_row)
              }}</span>
            </div>
            <div class="list-drawer__row">
              <span class="list-drawer__k">{{
                t("dns_provider.ddns_default_ttl")
              }}</span>
              <span class="list-drawer__v">
                {{ selected_row.ddns_default_ttl ?? "—" }}
                <span v-if="selected_row.ddns_default_ttl" class="prov-unit">{{
                  t("dns_provider.unit_second")
                }}</span>
              </span>
            </div>
          </div>

          <template #footer>
            <button
              class="list-act"
              :disabled="
                selected_row.id ? validatingIds.has(selected_row.id) : false
              "
              @click="validateRowCredentials(selected_row)"
            >
              {{ t("cert.action_verify") }}
            </button>
            <button
              class="list-act is-muted"
              @click="
                resetForm(selected_row);
                showModal = true;
              "
            >
              {{ t("common.edit") }}
            </button>
            <button class="list-act is-muted" @click="selected_id = null">
              {{ t("common.close") }}
            </button>
          </template>
        </DetailDrawer>
      </div>
    </div>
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
/* N18d：清单段。名称两行，动作列右对齐，搜索框锁 220 */
.prov-sec-search {
  margin-left: auto;
  flex: 0 0 220px;
  width: 220px;
}

.prov-name {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.prov-name__main {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.prov-name__sub {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.prov-cred {
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--v0-mut, #6a7480);
}

.prov-row-acts {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
  white-space: nowrap;
}
.table-empty :deep(.n-empty__description) {
  max-width: 520px;
  margin: 0 auto;
}
</style>
