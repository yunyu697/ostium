<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { PowerHealthSnapshot } from "@/api/systemPowerHealth";
import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";
import { useSysInfo } from "@/stores/systeminfo";

/**
 * 「这台设备」砖：两个环（CPU / 内存）+ 六格读数。
 * 环的百分比与六格读数都只用后端真实字段，缺读数给 `--`，不拿 0 冒充。
 * 磁盘没有「使用率」字段，这里给的是 SMART 温度（disk.temperature_c），
 * 与电源砖的磁盘卡同源不同粒度，刻意不重复报同一句话。
 */
const props = defineProps<{
  power: PowerHealthSnapshot | null;
  onlineCount: number | null;
}>();

const { t } = useI18n({ useScope: "global" });
const sysinfo = useSysInfo();

const RING_C = 2 * Math.PI * 58;

const hasSample = computed(() => sysinfo.lastSampleAt !== undefined);

const cpuPct = computed(() => {
  // 没有采样时 store 里是 0，直接渲染成 0% 就是拿 0 冒充读数，给破折号。
  if (!hasSample.value) return null;
  const raw = Number(sysinfo.router_status.global_cpu_info ?? NaN);
  if (!Number.isFinite(raw)) return null;
  return Math.max(0, Math.min(100, raw));
});

const mem = computed(() => sysinfo.router_status.mem);
const memTotal = computed(() => mem.value?.total_mem ?? 0);
const memUsed = computed(() => mem.value?.used_mem ?? 0);
const memPct = computed(() =>
  memTotal.value > 0
    ? Math.min(100, (memUsed.value / memTotal.value) * 100)
    : null,
);

const arc = (pct: number | null) => {
  const p = pct ?? 0;
  const len = (p / 100) * RING_C;
  return `${len.toFixed(1)} ${(RING_C - len).toFixed(1)}`;
};

const cpuArc = computed(() => arc(cpuPct.value));
const memArc = computed(() => arc(memPct.value));

const cpuText = computed(() =>
  cpuPct.value === null ? "--" : `${Math.round(cpuPct.value)}%`,
);
const cpuSub = computed(() => {
  const n = sysinfo.router_status.cpus?.length ?? 0;
  return n > 0 ? t("sysinfo.overview.device_cpu_sub", { n }) : "--";
});

const gb = (bytes: number) => (bytes / 1024 / 1024 / 1024).toFixed(1);
const memText = computed(() =>
  memPct.value === null ? "--" : `${Math.round(memPct.value)}%`,
);
const memSub = computed(() =>
  memTotal.value > 0
    ? t("sysinfo.overview.device_mem_sub", {
        used: gb(memUsed.value),
        total: gb(memTotal.value),
      })
    : "--",
);

const uptimeSecs = computed(() => Number(sysinfo.router_status.uptime ?? 0));
const uptimeNote = computed(() => {
  if (!Number.isFinite(uptimeSecs.value) || uptimeSecs.value <= 0) return "";
  const days = Math.floor(uptimeSecs.value / 86400);
  return days >= 1
    ? t("sysinfo.overview.device_uptime_days", { n: days })
    : t("sysinfo.overview.device_uptime_hours", {
        n: Math.max(1, Math.floor(uptimeSecs.value / 3600)),
      });
});

const tempC = computed(() => {
  const v = Number(sysinfo.router_status.global_cpu_temp ?? NaN);
  return Number.isFinite(v) && v > 0 ? v.toFixed(0) : null;
});

const diskTemp = computed(() => {
  const v = props.power?.disk?.temperature_c;
  return typeof v === "number" && v > 0 ? v.toFixed(0) : null;
});

const loadOne = computed(() => {
  const v = Number(sysinfo.router_status.load_avg?.one ?? NaN);
  return Number.isFinite(v) ? v.toFixed(2) : null;
});

const upsCharge = computed(() => {
  const ups = props.power?.ups;
  if (!ups?.available) return null;
  const charge = ups.charge_pct;
  return typeof charge === "number" ? Math.round(charge) : null;
});
const upsNote = computed(() => {
  const ups = props.power?.ups;
  if (!ups?.available) return null;
  return ups.on_battery
    ? t("power_health.state_on_battery")
    : t("power_health.state_online");
});

/** 上次启动 = 当前时刻回推 uptime；口径是面板本机时钟，不是设备 RTC。 */
const startedAt = computed(() => {
  if (!Number.isFinite(uptimeSecs.value) || uptimeSecs.value <= 0) return null;
  const d = new Date(Date.now() - uptimeSecs.value * 1000);
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return `${mm}-${dd}`;
});
</script>

<template>
  <section class="ov-card ov-span-device ov-device">
    <div class="ov-card-h">
      <div class="t">{{ t("sysinfo.overview.device_vitals") }}</div>
      <span v-if="uptimeNote" class="n">{{ uptimeNote }}</span>
      <span class="sp"></span>
    </div>
    <div class="ov-card-b">
      <OverviewEmpty
        v-if="!hasSample"
        :title="t('overview_ext.device_empty_title')"
        :hint="t('overview_ext.device_empty')"
        to="/about"
        :label="t('overview_ext.device_empty_to')"
      />
      <template v-else>
        <div class="ov-dev-rings">
          <svg
            class="ov-ring"
            viewBox="0 0 150 150"
            role="img"
            :aria-label="cpuText"
          >
            <circle class="ov-ring-base" cx="75" cy="75" r="58" />
            <circle
              v-if="cpuPct !== null && cpuPct > 0"
              class="ov-ring-arc is-cpu"
              cx="75"
              cy="75"
              r="58"
              :stroke-dasharray="cpuArc"
              transform="rotate(-90 75 75)"
            />
            <text class="ov-ring-v" x="75" y="73" text-anchor="middle">
              {{ cpuText }}
            </text>
            <text class="ov-ring-sub" x="75" y="92" text-anchor="middle">
              {{ cpuSub }}
            </text>
          </svg>
          <svg
            class="ov-ring"
            viewBox="0 0 150 150"
            role="img"
            :aria-label="memText"
          >
            <circle class="ov-ring-base" cx="75" cy="75" r="58" />
            <circle
              v-if="memPct !== null && memPct > 0"
              class="ov-ring-arc is-mem"
              cx="75"
              cy="75"
              r="58"
              :stroke-dasharray="memArc"
              transform="rotate(-90 75 75)"
            />
            <text class="ov-ring-v" x="75" y="73" text-anchor="middle">
              {{ memText }}
            </text>
            <text class="ov-ring-sub" x="75" y="92" text-anchor="middle">
              {{ memSub }}
            </text>
          </svg>
        </div>
        <div class="ov-dev-kv">
          <div class="kv">
            <span class="k">{{ t("sysinfo.cpu_temp") }}</span>
            <span class="v">
              {{ hasSample && tempC !== null ? tempC : "--"
              }}<span v-if="hasSample && tempC !== null" class="u">°C</span>
            </span>
          </div>
          <div class="kv">
            <span class="k">{{ t("sysinfo.overview.device_disk_temp") }}</span>
            <span class="v">
              {{ diskTemp ?? "--"
              }}<span v-if="diskTemp !== null" class="u">°C</span>
            </span>
          </div>
          <div class="kv">
            <span class="k">{{ t("sysinfo.overview.device_online") }}</span>
            <span class="v">{{ props.onlineCount ?? "--" }}</span>
          </div>
          <div class="kv">
            <span class="k">{{ t("sysinfo.overview.device_load") }}</span>
            <span class="v">{{
              hasSample && loadOne !== null ? loadOne : "--"
            }}</span>
          </div>
          <div class="kv">
            <span class="k">{{ t("sysinfo.overview.device_ups") }}</span>
            <span class="v">
              {{ upsCharge ?? "--"
              }}<span v-if="upsCharge !== null" class="u">%</span>
              <span v-if="upsNote" class="ov-dev-note">{{ upsNote }}</span>
            </span>
          </div>
          <div class="kv">
            <span class="k">{{ t("sysinfo.overview.device_start") }}</span>
            <span class="v">{{ startedAt ?? "--" }}</span>
          </div>
        </div>
      </template>
    </div>
  </section>
</template>
