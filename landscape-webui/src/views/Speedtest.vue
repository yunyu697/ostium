<script setup lang="ts">
/**
 * `/speedtest` — 链路 · 测速（帧 `docs/design/v0/screens.html` p-speedtest）。
 *
 * 页骨架：
 *   现场读数（下行 / 上行 / 延迟 / 丢包 / 上次测速；取不到就写「未取到」）
 *   配置（测试链路 / 下载时长 / 并发连接） + 动作与代价（开始测速）
 *   最近记录（只列最近 5 条：时间 / 对象 / 结果 / 耗时）
 *
 * 数据全部来自真实接口：`GET /speedtest`（历史与上次结果）、WAN 链路清单、
 * 链路质量探测（丢包）。「开始测速」把三项配置原样交给 `POST /speedtest/wan/run`，
 * 由后端按所选链路接口、下载时长和并发连接实跑，失败也写入最近记录。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { NButton, NInputNumber, NSelect, useMessage } from "naive-ui";

import PageFresh from "@/components/layout/PageFresh.vue";
import {
  get_speedtest,
  run_wan_speed,
  type SpeedtestSnapshot,
  type WanResult,
} from "@/api/systemSpeedtest";
import { get_all_wan_links } from "@/api/services/wan_link";
import {
  get_wan_quality,
  type WanQualitySnapshot,
} from "@/api/systemWanQuality";
import type { WanLink } from "@/lib/wan/wan_link";
import { wan_link_active, wan_link_label } from "@/lib/rail/link_rows";
import { clear_page_object, set_page_object } from "@/stores/pageObject";
import { clear_page_topbar, set_page_topbar } from "@/stores/pageTopbar";

const { t } = useI18n();
const message = useMessage();

const EMPTY_SNAPSHOT: SpeedtestSnapshot = {
  supported: false,
  installed: false,
  config: {
    iperf3_port: 5201,
    iperf3_iface: "",
    iperf3_autostart: false,
    wan_download_url: "",
    wan_upload_url: "",
    wan_latency_url: "",
    wan_download_bytes: 0,
    wan_upload_bytes: 0,
    updated_at: 0,
  },
  ifaces: [],
  server: {
    installed: false,
    running: false,
    unit: "",
    port: 0,
    iface: "",
    bind_ip: "",
    pid: null,
    autostart: false,
    last_error: "",
  },
  last_iperf3: null,
  wan: null,
  wan_history: [],
  iperf3_running: false,
  wan_running: false,
  now: 0,
};

const loading = ref(true);
const loadError = ref("");
const snapshot = ref<SpeedtestSnapshot>(EMPTY_SNAPSHOT);
const links = ref<WanLink[]>([]);
const quality = ref<WanQualitySnapshot | null>(null);
const selectedLinkId = ref("");
const durationSecs = ref(10);
const streams = ref(4);
const running = ref(false);
let pollTimer: number | null = null;

const selectedLink = computed<WanLink | null>(
  () => links.value.find((item) => item.id === selectedLinkId.value) ?? null,
);
const selectedLabel = computed(() =>
  selectedLink.value ? wan_link_label(selectedLink.value) : "—",
);
const linkOptions = computed(() =>
  links.value.map((item) => ({
    label: wan_link_label(item),
    value: item.id,
  })),
);
const durationOptions = computed(() =>
  [5, 10, 15, 30, 60].map((n) => ({
    label: t("speedtest.ps_duration_value", { n }),
    value: n,
  })),
);
const selectedHint = computed(() => {
  const link = selectedLink.value;
  if (!link) return "";
  return wan_link_active(link)
    ? t("speedtest.ps_link_hint_active")
    : t("speedtest.ps_link_hint_standby");
});
const linkTech = computed(() => {
  const link = selectedLink.value as any;
  if (!link) return "";
  const raw = String(
    link.kind?.kind ??
      link.kind?.t?.t ??
      link.ppp?.t ??
      link.v4?.model?.t ??
      link.kind?.t ??
      "",
  ).toLowerCase();
  if (raw.includes("pppoe") || raw.includes("ppp")) return "pppoe";
  return "connection";
});
const actionText = computed(() =>
  t("speedtest.ps_action_text", {
    name: selectedLabel.value,
    secs: durationSecs.value,
    keep: t(`speedtest.ps_keep_${linkTech.value}`),
  }),
);

const linkHistory = computed<WanResult[]>(() => {
  const list = snapshot.value.wan_history ?? [];
  if (!selectedLinkId.value) return list;
  return list.filter(
    (row) => !row.link_id || row.link_id === selectedLinkId.value,
  );
});
const lastOk = computed<WanResult | null>(
  () => linkHistory.value.find((row) => row.ok) ?? null,
);

function ifaceNames(link: WanLink | null): string[] {
  if (!link) return [];
  const anyLink = link as any;
  const names: string[] = [];
  for (const value of [
    typeof anyLink.section_iface_name === "function"
      ? anyLink.section_iface_name()
      : anyLink.section_iface_name,
    typeof anyLink.attach_iface_name === "function"
      ? anyLink.attach_iface_name()
      : anyLink.attach_iface_name,
  ]) {
    const text = String(value ?? "").trim();
    if (text && !names.includes(text)) names.push(text);
  }
  return names;
}

const selectedLoss = computed<string | null>(() => {
  const names = ifaceNames(selectedLink.value);
  if (!names.length) return null;
  const target = (quality.value?.targets ?? []).find(
    (item) => item.enabled && names.includes(item.iface) && item.latest,
  );
  const loss = target?.latest?.loss_pct;
  return typeof loss === "number" && Number.isFinite(loss)
    ? loss.toFixed(1)
    : null;
});

const live = computed(() => {
  const row = lastOk.value;
  return {
    down: row ? formatBig(row.download_mbps) : null,
    up: row ? formatBig(row.upload_mbps) : null,
    latency: row ? formatLatency(row.latency_ms) : null,
    loss: selectedLoss.value,
    at: row ? formatTime(row.tested_at, false) : null,
  };
});

const history = computed(() => linkHistory.value.slice(0, 5));

function formatBig(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "";
  if (value >= 100) return String(Math.round(value));
  return value.toFixed(1);
}

function formatShortMbps(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0M";
  if (value >= 100) return `${Math.round(value)}M`;
  return `${value.toFixed(1)}M`;
}

function formatLatency(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "";
  return value.toFixed(1);
}

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

function formatTime(seconds: number, withDate = true): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  if (Number.isNaN(date.getTime())) return "—";
  const now = new Date();
  const hm = `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();
  if (!withDate || sameDay) return hm;
  return `${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${hm}`;
}

function rowResult(row: WanResult): string {
  if (row.ok === false) {
    const raw = String(row.error ?? "").trim();
    const text = raw
      .replace(/^(下载测速失败|上传测速失败|延迟探测失败)[：:]\s*/, "")
      .split("\n")[0]
      .slice(0, 28);
    return t("speedtest.ps_failed", { error: text || t("common.unknown") });
  }
  return t("speedtest.ps_result_line", {
    down: formatShortMbps(row.download_mbps),
    up: formatShortMbps(row.upload_mbps),
    latency:
      Number.isFinite(row.latency_ms) && row.latency_ms > 0
        ? row.latency_ms.toFixed(1)
        : "—",
  });
}

function rowDuration(row: WanResult): string {
  const secs =
    row.duration_secs && row.duration_secs > 0
      ? row.duration_secs
      : Math.max(
          1,
          Math.round((row.download_secs ?? 0) + (row.upload_secs ?? 0)),
        );
  return t("speedtest.ps_seconds", { n: secs });
}

function rowObject(row: WanResult): string {
  if (row.link_name) return row.link_name;
  const hit = links.value.find((item) => item.id === row.link_id);
  return hit ? wan_link_label(hit) : selectedLabel.value;
}

function rowKey(row: WanResult, index: number): string {
  return `${row.tested_at}-${row.link_id ?? "none"}-${index}`;
}

const canRun = computed(
  () =>
    snapshot.value.supported &&
    !running.value &&
    !snapshot.value.wan_running &&
    !!selectedLinkId.value,
);
const busy = computed(() => running.value || snapshot.value.wan_running);

function syncTopbar() {
  if (selectedLink.value) {
    set_page_object(t("speedtest.ps_crumb_parent"), selectedLabel.value);
    set_page_topbar({
      meta: [t("speedtest.ps_topbar_note", { name: selectedLabel.value })],
    });
  } else {
    clear_page_object();
    clear_page_topbar();
  }
}

function pickDefaultLink() {
  if (links.value.some((item) => item.id === selectedLinkId.value)) return;
  const active = links.value.find((item) => wan_link_active(item));
  selectedLinkId.value = (active ?? links.value[0])?.id ?? "";
}

async function loadAll(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  const [snapRes, linksRes, qualityRes] = await Promise.allSettled([
    get_speedtest(),
    get_all_wan_links(),
    get_wan_quality(),
  ]);
  if (snapRes.status === "fulfilled") {
    snapshot.value = snapRes.value;
  } else {
    loadError.value =
      (snapRes.reason as any)?.message ?? String(snapRes.reason);
  }
  if (linksRes.status === "fulfilled") {
    links.value = linksRes.value ?? [];
  } else if (!loadError.value) {
    loadError.value =
      (linksRes.reason as any)?.message ?? String(linksRes.reason);
  }
  if (qualityRes.status === "fulfilled") {
    quality.value = qualityRes.value;
  }
  pickDefaultLink();
  syncTopbar();
  if (!silent) loading.value = false;
}

async function refresh() {
  await loadAll(false);
  if (!loadError.value) message.success(t("speedtest.ps_refreshed"));
}

async function runWan() {
  if (!canRun.value) return;
  running.value = true;
  try {
    await run_wan_speed({
      link_id: selectedLinkId.value,
      duration_secs: durationSecs.value,
      streams: streams.value,
    });
    message.success(t("speedtest.ps_done"));
  } catch (err: any) {
    message.error(err?.message ?? String(err));
  } finally {
    running.value = false;
    await loadAll(true);
  }
}

watch(selectedLabel, syncTopbar);
watch(
  () => busy.value,
  (value) => {
    if (pollTimer !== null) {
      window.clearInterval(pollTimer);
      pollTimer = null;
    }
    if (value && !running.value) {
      pollTimer = window.setInterval(() => {
        void loadAll(true);
      }, 4000);
    }
  },
);

onMounted(() => {
  void loadAll(false);
});

onBeforeUnmount(() => {
  if (pollTimer !== null) window.clearInterval(pollTimer);
  clear_page_object();
  clear_page_topbar();
});
</script>

<template>
  <div class="pg-page spt-page">
    <div class="pg-head spt-pg-head">
      <div>
        <h2 class="pg-title">{{ t("speedtest.title") }}</h2>
        <div class="pg-lede">{{ t("speedtest.lede") }}</div>
      </div>
      <PageFresh @refresh="refresh" />
      <div class="pg-actions">
        <n-button
          type="primary"
          :loading="busy"
          :disabled="!canRun"
          @click="runWan"
        >
          {{ busy ? t("speedtest.running") : t("speedtest.btn_run") }}
        </n-button>
      </div>
    </div>

    <div v-if="loading" class="spt-loading">
      <n-spin size="small" :description="t('common.loading')" />
    </div>

    <div v-if="loadError" class="spt-empty">
      <span>{{ t("speedtest.ps_load_error", { err: loadError }) }}</span>
      <n-button size="small" @click="refresh">
        {{ t("common.retry") }}
      </n-button>
    </div>

    <div v-if="!loading && !snapshot.supported" class="spt-empty">
      <span>{{ t("speedtest.unsupported") }}</span>
      <n-button size="small" @click="refresh">
        {{ t("common.refresh") }}
      </n-button>
    </div>

    <div class="spt-brick spt-live">
      <div class="spt-bh">
        <span class="t">{{ t("speedtest.ps_live_title") }}</span>
        <span class="s">{{ t("speedtest.ps_live_note") }}</span>
      </div>
      <div class="spt-live__row">
        <div class="spt-kv">
          <span class="k">{{ t("speedtest.kv_down") }}</span>
          <span v-if="live.down" class="big">
            {{ live.down }}<span class="unit">Mbps</span>
          </span>
          <span v-else class="big spt-na">
            {{ t("speedtest.ps_missing") }}
          </span>
        </div>
        <div class="spt-kv">
          <span class="k">{{ t("speedtest.kv_up") }}</span>
          <span v-if="live.up" class="big">
            {{ live.up }}<span class="unit">Mbps</span>
          </span>
          <span v-else class="big spt-na">
            {{ t("speedtest.ps_missing") }}
          </span>
        </div>
        <div class="spt-kv">
          <span class="k">{{ t("speedtest.kv_latency") }}</span>
          <span v-if="live.latency" class="mid">
            {{ live.latency }}<span class="unit">ms</span>
          </span>
          <span v-else class="mid spt-na">
            {{ t("speedtest.ps_missing") }}
          </span>
        </div>
        <div class="spt-kv">
          <span class="k">{{ t("speedtest.ps_loss") }}</span>
          <span v-if="live.loss !== null" class="mid">
            {{ live.loss }}<span class="unit">%</span>
          </span>
          <span v-else class="mid spt-na">
            {{ t("speedtest.ps_missing") }}
          </span>
        </div>
        <div class="spt-kv">
          <span class="k">{{ t("speedtest.ps_last_at") }}</span>
          <span v-if="live.at" class="mid">{{ live.at }}</span>
          <span v-else class="mid spt-na">
            {{ t("speedtest.ps_missing") }}
          </span>
        </div>
      </div>
    </div>

    <div v-if="!links.length && !loading" class="spt-empty">
      <span>{{ t("speedtest.ps_no_links") }}</span>
      <RouterLink :to="{ name: 'routes.links' }" class="spt-link">
        {{ t("speedtest.ps_go_links") }}
      </RouterLink>
    </div>

    <div class="spt-mid">
      <div class="spt-brick spt-config">
        <div class="spt-bh">
          <span class="t">{{ t("speedtest.ps_cfg_title") }}</span>
          <span class="s">{{ t("speedtest.ps_cfg_note") }}</span>
        </div>
        <div class="spt-field">
          <span class="lbl">{{ t("speedtest.ps_link") }}</span>
          <n-select
            class="spt-ctl"
            :value="selectedLinkId || null"
            :options="linkOptions"
            :placeholder="t('speedtest.ps_link_placeholder')"
            :disabled="busy || !links.length"
            @update:value="(v) => (selectedLinkId = String(v ?? ''))"
          />
          <span class="hint">{{ selectedHint }}</span>
        </div>
        <div class="spt-field">
          <span class="lbl">{{ t("speedtest.ps_duration") }}</span>
          <n-select
            class="spt-ctl"
            :value="durationSecs"
            :options="durationOptions"
            :disabled="busy"
            @update:value="(v) => (durationSecs = Number(v ?? 10))"
          />
          <span class="hint">{{ t("speedtest.ps_duration_hint") }}</span>
        </div>
        <div class="spt-field">
          <span class="lbl">{{ t("speedtest.ps_streams") }}</span>
          <n-input-number
            class="spt-ctl"
            :value="streams"
            :min="1"
            :max="16"
            :show-button="false"
            :disabled="busy"
            @update:value="(v) => (streams = Number(v ?? 4))"
          />
          <span class="hint">{{ t("speedtest.ps_streams_hint") }}</span>
        </div>
      </div>

      <div class="spt-brick spt-action">
        <div class="spt-bh">
          <span class="t">{{ t("speedtest.ps_action_title") }}</span>
          <span class="s">{{ t("speedtest.ps_action_note") }}</span>
        </div>
        <div class="spt-action__text">{{ actionText }}</div>
        <div>
          <n-button
            type="primary"
            class="spt-run"
            size="large"
            :loading="busy"
            :disabled="!canRun"
            @click="runWan"
          >
            {{ busy ? t("speedtest.running") : t("speedtest.btn_run") }}
          </n-button>
        </div>
      </div>
    </div>

    <div class="spt-brick spt-hist">
      <div class="spt-hist__head">
        <span class="t">{{ t("speedtest.ps_hist_title") }}</span>
        <span class="s">{{ t("speedtest.ps_hist_note") }}</span>
      </div>
      <div class="spt-thead">
        <span class="c-time">{{ t("speedtest.ps_col_time") }}</span>
        <span class="c-obj">{{ t("speedtest.ps_col_obj") }}</span>
        <span class="c-res">{{ t("speedtest.ps_col_result") }}</span>
        <span class="c-dur">{{ t("speedtest.ps_col_duration") }}</span>
      </div>
      <div v-if="!history.length" class="spt-empty spt-empty--hist">
        <span>{{ t("speedtest.ps_hist_empty") }}</span>
        <n-button size="small" :disabled="!canRun" @click="runWan">
          {{ t("speedtest.btn_run") }}
        </n-button>
      </div>
      <div
        v-for="(row, index) in history"
        :key="rowKey(row, index)"
        class="spt-trow"
      >
        <span class="c-time">{{ formatTime(row.tested_at, true) }}</span>
        <span class="c-obj">{{ rowObject(row) }}</span>
        <span class="c-res">{{ rowResult(row) }}</span>
        <span class="c-dur">{{ rowDuration(row) }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.spt-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}
.spt-page > * {
  flex: 0 0 auto;
}
.spt-brick {
  display: flex;
  flex-direction: column;
  min-width: 0;
  overflow: hidden;
  padding: 12px 20px;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
}
.spt-bh {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 8px;
}
.spt-bh .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #222b36);
}
.spt-bh .s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.spt-live {
  flex: 0 0 150px;
  height: 150px;
}
.spt-live__row {
  display: flex;
  gap: 32px;
  align-items: flex-end;
  flex: 1;
  min-height: 0;
}
.spt-kv {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.spt-kv .k {
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.spt-kv .big {
  font-size: 30px;
  font-weight: 700;
  letter-spacing: -0.02em;
  line-height: 1;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.spt-kv .mid {
  font-size: 24px;
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.spt-kv .unit {
  margin-left: 5px;
  font-size: 12px;
  font-weight: 500;
  color: var(--v0-mut, #6a7480);
}
.spt-kv .spt-na {
  font-size: 20px;
  font-weight: 600;
  color: var(--v0-faint, #98a1ad);
  letter-spacing: 0;
}
.spt-mid {
  display: flex;
  gap: 12px;
  flex: 0 0 250px;
  height: 250px;
}
.spt-config {
  flex: 1 1 auto;
  min-width: 0;
  padding-bottom: 0;
}
.spt-field {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 70px;
  flex: 0 0 70px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.spt-field .lbl {
  width: 120px;
  flex: 0 0 120px;
  font-size: 12px;
  color: #4a545f;
}
.spt-field .hint {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 11px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.spt-ctl {
  flex: 0 0 300px;
  width: 300px;
  max-width: 300px;
}
.spt-ctl :deep(.n-base-selection) {
  min-height: 40px;
  height: 40px;
  border-radius: 8px;
  --n-border-radius: 8px;
}
.spt-ctl :deep(.n-base-selection-label),
.spt-ctl :deep(.n-base-selection-input) {
  height: 40px;
  line-height: 40px;
  font-size: 12px;
}
.spt-ctl :deep(.n-input) {
  height: 40px;
  border-radius: 8px;
  font-size: 12px;
}
.spt-action {
  flex: 0 0 620px;
  width: 620px;
  padding-bottom: 16px;
}
.spt-action__text {
  flex: 1;
  min-height: 0;
  font-size: 12px;
  line-height: 1.7;
  color: #4a545f;
}
.spt-run {
  font-weight: 600;
}
.spt-hist {
  flex: 1 1 auto;
  min-height: 0;
  padding: 0;
}
.spt-hist__head {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 52px;
  flex: 0 0 52px;
  padding: 0 20px;
  border-bottom: 1px solid var(--v0-line2, #eef0f3);
}
.spt-hist__head .t {
  font-size: 15px;
  font-weight: 650;
  color: var(--v0-txt, #222b36);
}
.spt-hist__head .s {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}
.spt-thead,
.spt-trow {
  display: flex;
  align-items: center;
  min-width: 0;
}
.spt-thead {
  height: 36px;
  flex: 0 0 36px;
  padding: 0 8px;
  background: var(--v0-line2, #f4f6f8);
  color: var(--v0-faint, #98a1ad);
  font-size: 11px;
}
.spt-trow {
  height: 56px;
  flex: 0 0 56px;
  border-top: 1px solid var(--v0-line2, #eef0f3);
  font-size: 12px;
  color: var(--v0-txt, #161b23);
}
.spt-thead span,
.spt-trow span {
  padding: 0 12px;
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.spt-thead .c-time,
.spt-trow .c-time {
  width: 120px;
  flex: 0 0 120px;
}
.spt-thead .c-obj,
.spt-trow .c-obj {
  width: 200px;
  flex: 0 0 200px;
}
.spt-thead .c-res,
.spt-trow .c-res {
  flex: 1 1 auto;
}
.spt-thead .c-dur,
.spt-trow .c-dur {
  width: 100px;
  flex: 0 0 100px;
}
.spt-loading {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 20px;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
}
.spt-empty {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 20px;
  background: var(--v0-panel, #ffffff);
  border: 1px solid var(--v0-line, #e6e8ec);
  border-radius: 14px;
  color: var(--v0-mut, #6a7480);
  font-size: 13px;
}
.spt-empty--hist {
  border: 0;
  border-radius: 0;
  padding: 24px 20px;
  background: transparent;
}
.spt-link {
  color: var(--v0-acc, #2563eb);
  font-size: 12px;
  font-weight: 600;
  text-decoration: none;
}
.spt-link:hover {
  text-decoration: underline;
}
@media (min-width: 1920px) {
  .spt-page > .spt-pg-head {
    display: none !important;
  }
  .spt-page {
    flex: 1 1 auto;
    height: 100%;
    overflow: hidden;
  }
}
@media (max-width: 1519px) {
  .spt-mid {
    flex: 0 0 auto;
    height: auto;
    flex-direction: column;
  }
  .spt-action {
    flex: 0 0 auto;
    width: auto;
    min-height: 160px;
  }
  .spt-live__row {
    gap: 24px;
    flex-wrap: wrap;
  }
  .spt-live {
    flex: 0 0 auto;
    height: auto;
  }
}
@media (max-width: 759px) {
  .spt-thead .c-obj,
  .spt-trow .c-obj {
    display: none;
  }
  .spt-thead .c-time,
  .spt-trow .c-time {
    width: 88px;
    flex: 0 0 88px;
  }
  .spt-thead .c-dur,
  .spt-trow .c-dur {
    width: 64px;
    flex: 0 0 64px;
  }
  .spt-thead span,
  .spt-trow span {
    padding: 0 8px;
  }
}
</style>
