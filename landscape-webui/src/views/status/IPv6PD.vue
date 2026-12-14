<script lang="ts" setup>
import { get_all_ipv6pd_prefix_status } from "@/api/services/ipv6pd";
import type { IPV6PDPrefixStatus } from "@landscape-router/types/api/schemas";
import { link_label } from "@/lib/wan/wan_link";
import { useWanLinkStore } from "@/stores/wan_link";
import { useFrontEndStore } from "@/stores/front_end_config";
import { usePreferenceStore } from "@/stores/preference";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
const { t } = useI18n();
const wanLinkStore = useWanLinkStore();
const frontEndStore = useFrontEndStore();
const prefStore = usePreferenceStore();

onMounted(async () => {
  await get_info();
});

const loading = ref(false);
const now = ref(Date.now());
const infos = ref<{ label: string; value: IPV6PDPrefixStatus }[]>([]);

async function get_info() {
  try {
    loading.value = true;
    // The backend keys prefix statuses by the wan link uuid; resolve the
    // user-visible link label for display, falling back to the raw id.
    await wanLinkStore.UPDATE_INFO();
    let req_data = await get_all_ipv6pd_prefix_status();
    const result = [];
    for (const [key, value] of req_data) {
      result.push({
        label: link_label(wanLinkStore.links, key) || key,
        value,
      });
    }
    result.sort((a, b) => a.label.localeCompare(b.label));
    infos.value = result;
    now.value = Date.now();
  } finally {
    loading.value = false;
  }
}

function isValid(status: IPV6PDPrefixStatus): boolean {
  const actual = status.actual_prefix;
  return actual.last_update_time + actual.valid_lifetime * 1000 > now.value;
}

function prefix_text(status: IPV6PDPrefixStatus): string {
  const actual = status.actual_prefix;
  if (!actual.prefix_ip) return t("network.ipv6pd_page.no_prefix");
  return `${frontEndStore.MASK_INFO(actual.prefix_ip)}/${actual.prefix_len}`;
}

const count_note = computed(() =>
  infos.value.length
    ? t("network.ipv6pd_page.section_note")
    : t("network.ipv6pd_page.no_prefix_hint"),
);
</script>
<template>
  <!-- 原型 P.pd 是 kindPage:'form'：页头 + 一张「前缀与下发」卡，没有统计行。
   * 之前那四张 stat 全 0 又占掉整屏宽度，把唯一要看的前缀明细挤到第二屏。 -->
  <div class="pg-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("network.ipv6pd_page.title") }}</h1>
        <div class="pg-lede">{{ t("network.ipv6pd_page.lede") }}</div>
      </div>
      <PageFresh />
      <span class="pg-sp" />
      <div class="pg-actions">
        <n-button :loading="loading" @click="get_info">{{
          t("common.refresh")
        }}</n-button>
      </div>
    </div>

    <n-card class="pg-card">
      <template #header>
        <span>
          {{ t("network.ipv6pd_page.section") }}
          <span class="pg-note">{{ count_note }}</span>
        </span>
      </template>

      <n-spin :show="loading" :description="t('common.loading')">
        <div v-for="data in infos" :key="data.label" class="pd-block">
          <div class="pd-block__head">
            <span class="pd-block__iface">{{ data.label }}</span>
            <n-tag
              size="small"
              :bordered="false"
              :type="isValid(data.value) ? 'success' : 'default'"
            >
              {{
                isValid(data.value)
                  ? t("network.ipv6pd_page.prefix_valid")
                  : t("network.ipv6pd_page.prefix_expired")
              }}
            </n-tag>
          </div>
          <div class="ov-kv">
            <div>
              <div class="k">{{ t("lan_ipv6.prefix_info.prefix") }}</div>
              <div class="v">
                <span class="mono">{{ prefix_text(data.value) }}</span>
              </div>
            </div>
            <div>
              <div class="k">
                {{ t("lan_ipv6.prefix_info.prefix_len_status") }}
              </div>
              <div class="v">
                <n-tag
                  v-if="data.value.meets_expected_pd_len === true"
                  :bordered="false"
                  type="success"
                  size="small"
                >
                  {{ t("lan_ipv6.prefix_info.prefix_len_matches") }}
                </n-tag>
                <n-tag
                  v-else-if="data.value.meets_expected_pd_len === false"
                  :bordered="false"
                  type="warning"
                  size="small"
                >
                  {{ t("lan_ipv6.prefix_info.prefix_len_mismatch") }}
                </n-tag>
                <span v-else class="v-empty">-</span>
              </div>
            </div>
            <div>
              <div class="k">
                {{ t("lan_ipv6.prefix_info.ip_preferred_time") }}
              </div>
              <div class="v">
                <DurationTime
                  :seconds="data.value.actual_prefix.preferred_lifetime"
                  mode="detailed"
                />
              </div>
            </div>
            <div>
              <div class="k">{{ t("lan_ipv6.prefix_info.ip_valid_time") }}</div>
              <div class="v">
                <DurationTime
                  :seconds="data.value.actual_prefix.valid_lifetime"
                  mode="detailed"
                />
              </div>
            </div>
            <div>
              <div class="k">{{ t("lan_ipv6.prefix_info.last_update") }}</div>
              <div class="v">
                <n-time
                  :time="data.value.actual_prefix.last_update_time"
                  format="yyyy-MM-dd HH:mm:ss"
                  :time-zone="prefStore.timezone"
                />
              </div>
            </div>
          </div>
        </div>

        <div v-if="!infos.length && !loading" class="pd-empty">
          <n-empty :description="t('network.ipv6pd_empty')" />
        </div>
      </n-spin>
    </n-card>
  </div>
</template>

<style scoped>
.pd-block + .pd-block {
  margin-top: 20px;
  padding-top: 20px;
  border-top: 1px solid var(--hig-separator);
}

.pd-block__head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.pd-block__iface {
  font-size: 13px;
  font-weight: 600;
  font-family: var(--font-mono);
}

.ov-kv {
  grid-template-columns: repeat(3, minmax(0, 1fr));
}

.mono {
  overflow-wrap: anywhere;
}

@media (max-width: 1024px) {
  .ov-kv {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 600px) {
  .ov-kv {
    grid-template-columns: minmax(0, 1fr);
  }
}

.pd-empty {
  padding: 32px 0;
}

.v-empty {
  color: var(--hig-text3);
}
</style>
