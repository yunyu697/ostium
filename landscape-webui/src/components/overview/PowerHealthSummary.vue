<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { PowerHealthSnapshot } from "@/api/systemPowerHealth";

/**
 * 概览页的电源 / 磁盘摘要：只读 /system/power-health 的快照，不重复采集。
 * 降级一律给真实原因（工具缺失 / 设备不可用 / 未采集），不用灰色结论盖过去。
 */
const props = defineProps<{
  snapshot: PowerHealthSnapshot | null;
  powerAlerts: number;
}>();

const { t } = useI18n({ useScope: "global" });

const ups = computed(() => props.snapshot?.ups ?? null);
const disk = computed(() => props.snapshot?.disk ?? null);

const upsTone = computed(() => {
  const state = ups.value?.state;
  if (state === "low_battery") return "coral";
  if (state === "on_battery") return "amber";
  if (state === "online") return "mint";
  return "";
});

const upsLabel = computed(() => {
  switch (ups.value?.state) {
    case "online":
      return t("power_health.state_online");
    case "on_battery":
      return t("power_health.state_on_battery");
    case "low_battery":
      return t("power_health.state_low_battery");
    default:
      return t("power_health.state_unavailable");
  }
});

const diskTone = computed(() => {
  const state = disk.value?.state;
  if (state === "warn") return "coral";
  if (state === "healthy") return "mint";
  return "";
});

const diskLabel = computed(() => {
  switch (disk.value?.state) {
    case "healthy":
      return t("power_health.state_healthy");
    case "warn":
      return t("power_health.state_warn");
    default:
      return t("power_health.state_unavailable");
  }
});

/** 降级原因：优先用后端给的真实 reason，其次是工具缺失的固定口径。 */
const upsReason = computed(() => {
  if (!props.snapshot) return t("power_health.load_failed");
  if (ups.value?.available) return "";
  if (!props.snapshot.upsc_present) return t("power_health.missing_upsc");
  return ups.value?.reason || t("power_health.nas_hint");
});

const diskReason = computed(() => {
  if (!props.snapshot) return t("power_health.load_failed");
  if (disk.value?.available) return "";
  if (!props.snapshot.smartctl_present)
    return t("power_health.missing_smartctl");
  return disk.value?.reason || t("power_health.disk_hint");
});

const diskWarns = computed(() => disk.value?.warn_reasons ?? []);

/** 采集工具缺失时，空态不能只报「读不到」，要说清装什么才有数。 */
const toolsMissing = computed(
  () =>
    !!props.snapshot &&
    (!props.snapshot.upsc_present || !props.snapshot.smartctl_present),
);

const alertTone = computed(() => (props.powerAlerts > 0 ? "amber" : "mint"));

function pct(value: number | null | undefined) {
  return value === null || value === undefined ? "--" : `${Math.round(value)}`;
}

function runtime(value: number | null | undefined) {
  if (value === null || value === undefined) return "--";
  if (value >= 3600) return (value / 3600).toFixed(1);
  return `${Math.round(value / 60)}`;
}

function runtimeUnit(value: number | null | undefined) {
  if (value === null || value === undefined) return t("power_health.unit_min");
  return value >= 3600
    ? t("power_health.unit_hours")
    : t("power_health.unit_min");
}

function num(value: number | null | undefined, unit = "") {
  if (value === null || value === undefined) return "--";
  return `${value}${unit}`;
}

const updatedAt = computed(() => {
  const at = props.snapshot?.updated_at;
  if (!at) return t("power_health.never");
  const date = new Date(at * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getMonth() + 1}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(
    date.getMinutes(),
  )}`;
});
</script>

<template>
  <section class="ov-card ov-span-2">
    <div class="ov-card-h">
      <div class="t">{{ t("sysinfo.overview.power_card") }}</div>
      <span class="n">{{ t("sysinfo.overview.power_note") }}</span>
      <span class="sp"></span>
      <span class="ov-chip" :data-tone="alertTone">
        {{
          powerAlerts > 0
            ? t("sysinfo.overview.power_alerts", { n: powerAlerts })
            : t("sysinfo.overview.power_alerts_none")
        }}
      </span>
      <RouterLink
        class="ov-link"
        :to="{ name: 'routes.power-health' }"
        custom
        v-slot="{ href, navigate }"
      >
        <a :href="href" @click="navigate">
          {{ t("sysinfo.overview.power_details") }}
        </a>
      </RouterLink>
    </div>
    <div class="ov-card-b">
      <div class="ov-ph-grid">
        <div class="ov-ph-seg">
          <div class="ov-ph-h">
            <span class="ov-ph-t">{{ t("power_health.ups_card") }}</span>
            <span class="ov-chip" :data-tone="upsTone">{{ upsLabel }}</span>
          </div>
          <div class="ov-metrics is-compact">
            <div class="ov-metric">
              <div class="k">{{ t("power_health.charge") }}</div>
              <div class="v" :class="{ empty: ups?.charge_pct == null }">
                {{ pct(ups?.charge_pct)
                }}<span class="u">{{ t("power_health.unit_pct") }}</span>
              </div>
            </div>
            <div class="ov-metric">
              <div class="k">{{ t("power_health.runtime") }}</div>
              <div class="v" :class="{ empty: ups?.runtime_secs == null }">
                {{ runtime(ups?.runtime_secs)
                }}<span class="u">{{ runtimeUnit(ups?.runtime_secs) }}</span>
              </div>
            </div>
            <div class="ov-metric">
              <div class="k">{{ t("power_health.load") }}</div>
              <div class="v" :class="{ empty: ups?.load_pct == null }">
                {{ pct(ups?.load_pct)
                }}<span class="u">{{ t("power_health.unit_pct") }}</span>
              </div>
            </div>
            <div class="ov-metric">
              <div class="k">{{ t("power_health.input_voltage") }}</div>
              <div class="v" :class="{ empty: ups?.input_voltage == null }">
                {{ num(ups?.input_voltage)
                }}<span class="u">{{ t("power_health.unit_volt") }}</span>
              </div>
            </div>
          </div>
          <div v-if="upsReason" class="ov-cap">
            <span class="ov-dot is-gray"></span>
            {{ upsReason }}
          </div>
          <div v-else class="ov-cap">
            <span class="ov-dot is-mint"></span>
            {{ ups?.name || "—"
            }}<template v-if="ups?.model"> · {{ ups.model }}</template>
          </div>
        </div>

        <div class="ov-ph-seg">
          <div class="ov-ph-h">
            <span class="ov-ph-t">{{ t("power_health.disk_card") }}</span>
            <span class="ov-chip" :data-tone="diskTone">{{ diskLabel }}</span>
          </div>
          <div class="ov-metrics is-compact">
            <div class="ov-metric">
              <div class="k">{{ t("power_health.temperature") }}</div>
              <div class="v" :class="{ empty: disk?.temperature_c == null }">
                {{ pct(disk?.temperature_c) }}<span class="u">℃</span>
              </div>
            </div>
            <div class="ov-metric">
              <div class="k">{{ t("power_health.reallocated") }}</div>
              <div
                class="v"
                :class="{ empty: disk?.reallocated_sectors == null }"
              >
                {{ num(disk?.reallocated_sectors) }}
              </div>
            </div>
            <div class="ov-metric">
              <div class="k">{{ t("power_health.pending") }}</div>
              <div class="v" :class="{ empty: disk?.pending_sectors == null }">
                {{ num(disk?.pending_sectors) }}
              </div>
            </div>
            <div class="ov-metric">
              <div class="k">{{ t("power_health.uncorrectable") }}</div>
              <div
                class="v"
                :class="{ empty: disk?.uncorrectable_sectors == null }"
              >
                {{ num(disk?.uncorrectable_sectors) }}
              </div>
            </div>
          </div>
          <div v-if="diskReason" class="ov-cap">
            <span class="ov-dot is-gray"></span>
            {{ diskReason }}
          </div>
          <div v-else class="ov-cap">
            <span class="ov-dot is-mint"></span>
            {{ disk?.device || "—"
            }}<template v-if="diskWarns.length">
              · {{ diskWarns.join("、") }}</template
            ><template v-else> · {{ t("power_health.no_warns") }}</template>
          </div>
        </div>
        <div v-if="toolsMissing" class="ov-cap ov-cap-hint">
          <span class="ov-dot is-gray"></span>
          {{ t("sysinfo.overview.power_hint_tools") }}
        </div>
      </div>
      <div class="ov-sub">
        <span>{{ t("power_health.updated") }}：{{ updatedAt }}</span>
        <span
          >{{ t("power_health.events_card") }}：{{
            snapshot?.events?.length ?? 0
          }}</span
        >
      </div>
    </div>
  </section>
</template>
