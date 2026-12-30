<script lang="ts" setup>
import PageFresh from "@/components/layout/PageFresh.vue";
import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_speedtest,
  install_iperf3,
  run_iperf3_client,
  run_wan_speed,
  save_speedtest_config,
  start_iperf3_server,
  stop_iperf3_server,
  type Iperf3Result,
  type SpeedtestConfig,
  type SpeedtestSnapshot,
  type WanResult,
} from "@/api/systemSpeedtest";
import { computed, onBeforeUnmount, onMounted, reactive, ref } from "vue";
import { errorText, notifyError } from "@/lib/http/error";
import {
  NAlert,
  NButton,
  NInput,
  NInputNumber,
  NModal,
  NSelect,
  NSwitch,
  useMessage,
} from "naive-ui";
import { useI18n } from "vue-i18n";

/**
 * 测速页（N68）：按 T5 单功能页骨架（帧 f-t5）重排。
 *
 * 旧页是两张 `pg-card` 上下堆：iperf3 卡把服务器与客户端九条字段全摊在页面上，
 * WAN 卡把体积、折叠端点与历史表挤在一起，页头只有标题没有动作，主色键埋在砖里。
 * 帧 f-t5 的形态是「页头两枚按钮（一枚主色）→ 读数砖（kv 标签 + big/mid 数值）
 * → 段体清单」，所以：
 *   段 1「最近一次」只放下行/上行/延迟/时刻四个真值；
 *   段 2「历史」用 T2 的行表（ListTable line 档，段头 44 / 表头 36 / 行 56）；
 *   段 3「iperf3 局域网」只留状态行与上次结果，服务器与客户端参数各自收进 560 弹窗。
 * 参数弹窗用 T4 字段行（70 / 标签 120 / 控件 300 / 输入 40），页面上不再出现表单。
 */

const { t } = useI18n();
const message = useMessage();

const HISTORY_LEN = 5;

function config_defaults(): SpeedtestConfig {
  return {
    iperf3_port: 5201,
    iperf3_iface: "",
    iperf3_autostart: false,
    wan_download_url: "https://speed.cloudflare.com/__down?bytes={bytes}",
    wan_upload_url: "https://speed.cloudflare.com/__up",
    wan_latency_url: "https://speed.cloudflare.com/__down?bytes=0",
    wan_download_bytes: 25_000_000,
    wan_upload_bytes: 10_000_000,
    updated_at: 0,
  };
}

const snapshot = ref<SpeedtestSnapshot>({
  supported: true,
  installed: false,
  config: config_defaults(),
  ifaces: [],
  server: {
    installed: false,
    running: false,
    unit: "ostium-iperf3-server",
    port: 5201,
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
});

const loading = ref(true);
const loadError = ref("");
const installing = ref(false);
const serverBusy = ref(false);
const clientBusy = ref(false);
const wanBusy = ref(false);
const wanLoaded = ref(false);
const clientLoaded = ref(false);

const paramsOpen = ref(false);
const serverOpen = ref(false);
const clientOpen = ref(false);

const serverForm = reactive({
  iface: "",
  port: 5201,
  autostart: false,
});

const clientForm = reactive({
  host: "",
  port: 5201,
  duration_secs: 10,
  streams: 1,
  direction: "upload" as "upload" | "download",
  bind_iface: "",
});

const wanForm = reactive({
  wan_download_url: "",
  wan_upload_url: "",
  wan_latency_url: "",
  wan_download_bytes: 25_000_000,
  wan_upload_bytes: 10_000_000,
});

let pollTimer: number | undefined;
let busySince = 0;
const POLL_MAX_MS = 10 * 60 * 1000;

const ifaceOptions = computed(() =>
  snapshot.value.ifaces.map((item) => ({
    label: `${item.name} · ${item.ipv4}`,
    value: item.name,
  })),
);

const bindOptions = computed(() => [
  { label: t("speedtest.bind_none"), value: "" },
  ...ifaceOptions.value,
]);

const directionOptions = computed(() => [
  { label: t("speedtest.direction_upload"), value: "upload" },
  { label: t("speedtest.direction_download"), value: "download" },
]);

const serverCanStart = computed(
  () =>
    snapshot.value.supported &&
    snapshot.value.installed &&
    serverForm.iface.length > 0 &&
    Number(serverForm.port) >= 1024,
);

const clientCanRun = computed(
  () =>
    clientForm.host.trim().length > 0 &&
    Number(clientForm.port) > 0 &&
    Number(clientForm.duration_secs) > 0 &&
    Number(clientForm.streams) > 0,
);

const wanCanSave = computed(() => {
  const urls = [
    wanForm.wan_download_url,
    wanForm.wan_upload_url,
    wanForm.wan_latency_url,
  ];
  if (urls.some((url) => url.trim().length === 0)) return false;
  const sizeOk = (bytes: number) => bytes >= 1_000_000 && bytes <= 100_000_000;
  return (
    sizeOk(Number(wanForm.wan_download_bytes)) &&
    sizeOk(Number(wanForm.wan_upload_bytes))
  );
});

const serverState = computed(() => {
  if (!snapshot.value.installed) return t("speedtest.server_not_installed");
  return snapshot.value.server.running
    ? t("speedtest.server_running")
    : t("speedtest.server_stopped");
});

// 段 3 的状态行：把「未运行 / 运行中 接口 · IP:端口 · PID」拼成一句，空值不占位。
const iperfNote = computed(() => {
  const server = snapshot.value.server;
  if (!snapshot.value.installed) return t("speedtest.iperf3_not_installed");
  if (!server.running) {
    return t("speedtest.iperf3_stopped_note", {
      unit: server.unit,
      port: server.port,
    });
  }
  const where = [server.iface, server.bind_ip].filter(Boolean).join(" · ");
  return t("speedtest.iperf3_running_note", {
    where,
    port: String(server.port),
    pid: server.pid === null ? "—" : String(server.pid),
  });
});

const histMeta = computed(() =>
  t("speedtest.hist_meta", {
    shown: snapshot.value.wan_history.length,
    total: snapshot.value.wan_history.length,
    cap: HISTORY_LEN,
  }),
);

const histCols = computed<ListColumn[]>(() => [
  { key: "time", label: t("speedtest.col_time"), w: "190px" },
  { key: "down", label: t("speedtest.col_down"), w: "120px", align: "right" },
  { key: "up", label: t("speedtest.col_up"), w: "120px", align: "right" },
  {
    key: "latency",
    label: t("speedtest.col_latency"),
    w: "100px",
    align: "right",
  },
  {
    key: "down_size",
    label: t("speedtest.col_down_size"),
    w: "120px",
    align: "right",
  },
  {
    key: "up_size",
    label: t("speedtest.col_up_size"),
    w: "120px",
    align: "right",
  },
  // 尾列吃掉剩余宽度：读数按顺序贴着左缘排，不在 2560 档被平摊成一排孤立的数字。
  { key: "pad", label: "" },
]);

const histRows = computed<WanResult[]>(() => snapshot.value.wan_history);

const busy = computed(() => wanBusy.value || snapshot.value.wan_running);

function applySnapshot(next: SpeedtestSnapshot) {
  snapshot.value = next;
  serverForm.iface = next.server.iface || next.ifaces[0]?.name || "";
  serverForm.port = next.server.port;
  serverForm.autostart = next.server.autostart;

  if (!clientLoaded.value) {
    clientForm.host = next.server.bind_ip || next.ifaces[0]?.ipv4 || "";
    clientForm.port = next.server.port;
    clientLoaded.value = true;
  }
  if (!wanLoaded.value) {
    wanForm.wan_download_url = next.config.wan_download_url;
    wanForm.wan_upload_url = next.config.wan_upload_url;
    wanForm.wan_latency_url = next.config.wan_latency_url;
    wanForm.wan_download_bytes = next.config.wan_download_bytes;
    wanForm.wan_upload_bytes = next.config.wan_upload_bytes;
    wanLoaded.value = true;
  }
}

async function refresh(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    applySnapshot(await get_speedtest());
  } catch (error) {
    loadError.value = errorText(error);
  } finally {
    if (!silent) loading.value = false;
  }
}

onMounted(async () => {
  await refresh();
  pollTimer = window.setInterval(() => {
    if (document.hidden || loading.value) return;
    const running = snapshot.value.wan_running || snapshot.value.iperf3_running;
    if (!running) {
      busySince = 0;
      return;
    }
    if (!busySince) busySince = Date.now();
    // 后端最慢一轮（下载 120s + 上传 120s + 延迟 30s）也到不了 10 分钟，
    // 超过就不再打接口：万一后端把「在跑」写坏，界面不该跟着无限轮询。
    if (Date.now() - busySince > POLL_MAX_MS) return;
    void refresh(true);
  }, 5000);
});

onBeforeUnmount(() => {
  if (pollTimer) window.clearInterval(pollTimer);
});

function formatTime(seconds: number): string {
  if (!seconds) return "—";
  const date = new Date(seconds * 1000);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

// 大数只给一位小数：40px 字号里两位小数会把下行读数挤到换行。
function formatMbps(value: number): string {
  return value > 0 ? value.toFixed(1) : "—";
}

function formatLatency(value: number): string {
  return value > 0 ? value.toFixed(0) : "—";
}

function formatBytes(bytes: number): string {
  if (bytes <= 0) return "—";
  if (bytes >= 1_000_000_000) return `${(bytes / 1_000_000_000).toFixed(2)} GB`;
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
  if (bytes >= 1_000) return `${(bytes / 1_000).toFixed(1)} KB`;
  return `${bytes} B`;
}

function directionText(direction: string): string {
  return direction === "download"
    ? t("speedtest.direction_download")
    : t("speedtest.direction_upload");
}

async function runWan() {
  if (!snapshot.value.supported || busy.value) return;
  wanBusy.value = true;
  try {
    await run_wan_speed();
    message.success(t("speedtest.wan_ok"));
  } catch (error) {
    // 30s axios 超时先到、后端还在跑时不报错刷屏：刷新一次看现场。
    notifyError(message, error);
  } finally {
    wanBusy.value = false;
    await refresh();
  }
}

function openServer() {
  serverOpen.value = true;
}

function openClient() {
  clientOpen.value = true;
}

function openParams() {
  paramsOpen.value = true;
}

async function install() {
  installing.value = true;
  try {
    applySnapshot(await install_iperf3());
    message.success(t("speedtest.install_ok"));
  } catch (error) {
    notifyError(message, error);
  } finally {
    installing.value = false;
  }
}

async function startServer() {
  if (!serverCanStart.value) {
    message.warning(t("speedtest.server_form_incomplete"));
    return;
  }
  serverBusy.value = true;
  try {
    applySnapshot(
      await start_iperf3_server({
        port: Number(serverForm.port),
        iface: serverForm.iface,
        autostart: serverForm.autostart,
      }),
    );
    message.success(t("speedtest.server_started"));
  } catch (error) {
    notifyError(message, error);
  } finally {
    serverBusy.value = false;
  }
}

async function stopServer() {
  serverBusy.value = true;
  try {
    applySnapshot(await stop_iperf3_server());
    message.success(t("speedtest.server_stopped_ok"));
  } catch (error) {
    notifyError(message, error);
  } finally {
    serverBusy.value = false;
  }
}

async function runClient() {
  if (!clientCanRun.value) {
    message.warning(t("speedtest.client_form_incomplete"));
    return;
  }
  clientBusy.value = true;
  try {
    const result: Iperf3Result = await run_iperf3_client({
      host: clientForm.host.trim(),
      port: Number(clientForm.port),
      duration_secs: Number(clientForm.duration_secs),
      streams: Number(clientForm.streams),
      direction: clientForm.direction,
      bind_iface: clientForm.bind_iface,
    });
    snapshot.value.last_iperf3 = result;
    message.success(t("speedtest.client_ok"));
    clientOpen.value = false;
  } catch (error) {
    notifyError(message, error);
  } finally {
    clientBusy.value = false;
  }
}

async function saveWanConfig() {
  if (!wanCanSave.value) {
    message.warning(t("speedtest.config_incomplete"));
    return;
  }
  try {
    applySnapshot(
      await save_speedtest_config({
        ...snapshot.value.config,
        ...wanForm,
      }),
    );
    message.success(t("speedtest.config_saved"));
    paramsOpen.value = false;
  } catch (error) {
    notifyError(message, error);
  }
}
</script>

<template>
  <div class="pg-page spt-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("speedtest.title") }}</h1>
        <div class="pg-lede">{{ t("speedtest.lede") }}</div>
      </div>
      <NButton size="small" :disabled="!snapshot.supported" @click="openParams">
        {{ t("speedtest.btn_params") }}
      </NButton>
      <NButton
        type="primary"
        size="small"
        :loading="busy"
        :disabled="!snapshot.supported"
        @click="runWan"
      >
        {{ busy ? t("speedtest.running") : t("speedtest.btn_run") }}
      </NButton>
      <PageFresh @refresh="refresh()" />
    </div>

    <NAlert v-if="loadError" type="error" :bordered="false">
      <span>{{ loadError }}</span>
      <button type="button" class="list-act" @click="refresh()">
        {{ t("common.retry") }}
      </button>
    </NAlert>
    <NAlert v-else-if="!snapshot.supported" type="warning" :bordered="false">
      {{ t("speedtest.unsupported") }}
    </NAlert>

    <!-- 段 1 最近一次：帧 f-t5 的读数砖——kv 标签 11 号 + big 40 下行 / mid 26 其余 -->
    <section class="pg-sec pg-sec--panel spt-last">
      <div class="pg-sec__head">
        {{ t("speedtest.sec_last") }}
        <span class="pg-note">{{ t("speedtest.sec_last_note") }}</span>
      </div>
      <div class="pg-sec__body">
        <div v-if="snapshot.wan" class="spt-kv">
          <div class="kv">
            <span class="k">{{ t("speedtest.kv_down") }}</span>
            <span class="v is-big"
              >{{ formatMbps(snapshot.wan.download_mbps)
              }}<span class="unit">Mbps</span></span
            >
          </div>
          <div class="kv">
            <span class="k">{{ t("speedtest.kv_up") }}</span>
            <span class="v is-mid"
              >{{ formatMbps(snapshot.wan.upload_mbps)
              }}<span class="unit">Mbps</span></span
            >
          </div>
          <div class="kv">
            <span class="k">{{ t("speedtest.kv_latency") }}</span>
            <span class="v is-mid"
              >{{ formatLatency(snapshot.wan.latency_ms)
              }}<span class="unit">ms</span></span
            >
          </div>
          <div class="kv">
            <span class="k">{{ t("speedtest.kv_at") }}</span>
            <span class="v is-text">{{
              formatTime(snapshot.wan.tested_at)
            }}</span>
          </div>
        </div>
        <p v-else-if="wanBusy" class="spt-empty">
          {{ t("speedtest.last_busy") }}
          <button type="button" class="list-act" @click="refresh()">
            {{ t("common.refresh") }}
          </button>
        </p>
        <p v-else class="spt-empty">
          {{ t("speedtest.last_empty") }}
          <button
            type="button"
            class="list-act"
            :disabled="!snapshot.supported"
            @click="runWan"
          >
            {{ t("speedtest.btn_run") }}
          </button>
        </p>
        <p v-if="snapshot.server.last_error" class="spt-err">
          {{ t("speedtest.last_err", { err: snapshot.server.last_error }) }}
        </p>
      </div>
    </section>

    <!-- 段 2 历史：T2 行表，段头 44 + 表头 36 + 行 56；按内容高，不把段 3 顶到屏幕底 -->
    <section class="pg-sec pg-sec--panel spt-hist">
      <div class="pg-sec__head">
        {{ t("speedtest.sec_hist") }}
        <span class="pg-note">{{
          t("speedtest.sec_hist_note", { n: HISTORY_LEN })
        }}</span>
        <div class="pg-sec__act">
          <span class="spt-meta">{{ histMeta }}</span>
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="histCols"
          :rows="histRows"
          density="line"
          :loading="loading"
          :empty-title="t('speedtest.hist_empty_title')"
          :empty-hint="t('speedtest.hist_empty_hint', { n: HISTORY_LEN })"
          :empty-label="t('speedtest.btn_run')"
          empty-clickable
          @empty-action="runWan"
        >
          <template #cell-time="{ row }">
            <span class="spt-mono spt-dim">{{
              formatTime(row.tested_at)
            }}</span>
          </template>
          <template #cell-down="{ row }">
            <span class="spt-num">{{ formatMbps(row.download_mbps) }}</span>
          </template>
          <template #cell-up="{ row }">
            <span class="spt-num">{{ formatMbps(row.upload_mbps) }}</span>
          </template>
          <template #cell-latency="{ row }">
            <span class="spt-num">{{ formatLatency(row.latency_ms) }}</span>
          </template>
          <template #cell-down_size="{ row }">
            <span class="spt-num">{{ formatBytes(row.download_bytes) }}</span>
          </template>
          <template #cell-up_size="{ row }">
            <span class="spt-num">{{ formatBytes(row.upload_bytes) }}</span>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- 段 3 iperf3：只留状态与上次结果，参数收进两枚弹窗 -->
    <section class="pg-sec pg-sec--panel spt-iperf">
      <div class="pg-sec__head">
        {{ t("speedtest.sec_iperf") }}
        <span class="pg-note">{{ iperfNote }}</span>
        <div class="pg-sec__act">
          <button type="button" class="list-act" @click="openServer">
            {{ t("speedtest.act_server") }}
          </button>
          <button
            type="button"
            class="list-act"
            :disabled="!snapshot.installed"
            @click="openClient"
          >
            {{ t("speedtest.act_client") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <div v-if="snapshot.last_iperf3" class="spt-kv">
          <div class="kv">
            <span class="k">{{ t("speedtest.kv_mbps") }}</span>
            <span class="v is-mid"
              >{{ formatMbps(snapshot.last_iperf3.mbps)
              }}<span class="unit">Mbps</span></span
            >
          </div>
          <div class="kv">
            <span class="k">{{ t("speedtest.retransmits") }}</span>
            <span class="v is-text">{{
              snapshot.last_iperf3.retransmits
            }}</span>
          </div>
          <div class="kv">
            <span class="k">{{ t("speedtest.bytes") }}</span>
            <span class="v is-text">{{
              formatBytes(snapshot.last_iperf3.bytes)
            }}</span>
          </div>
          <div class="kv">
            <span class="k">{{ t("speedtest.kv_at") }}</span>
            <span class="v is-text">{{
              formatTime(snapshot.last_iperf3.tested_at)
            }}</span>
          </div>
        </div>
        <p v-else class="spt-empty">
          {{ t("speedtest.iperf_empty") }}
          <button
            type="button"
            class="list-act"
            :disabled="!snapshot.installed"
            @click="openClient"
          >
            {{ t("speedtest.act_client") }}
          </button>
        </p>
        <p v-if="snapshot.last_iperf3" class="spt-foot">
          {{
            t("speedtest.iperf_last", {
              host: snapshot.last_iperf3.host,
              direction: directionText(snapshot.last_iperf3.direction),
              streams: snapshot.last_iperf3.streams,
              secs: snapshot.last_iperf3.seconds,
            })
          }}
        </p>
      </div>
    </section>

    <!-- 弹窗 A 测速参数（T4 字段行 70 / 标签 120 / 控件 300 / 输入 40） -->
    <NModal
      v-model:show="paramsOpen"
      preset="card"
      :title="t('speedtest.p_title')"
      style="width: 560px"
      :mask-closable="false"
    >
      <div class="form-grid is-single">
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.p_down_bytes") }}</span>
          <div class="form-ctl is-auto">
            <NInputNumber
              v-model:value="wanForm.wan_download_bytes"
              :min="1000000"
              :max="100000000"
              :step="1000000"
              :show-button="false"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.p_up_bytes") }}</span>
          <div class="form-ctl is-auto">
            <NInputNumber
              v-model:value="wanForm.wan_upload_bytes"
              :min="1000000"
              :max="100000000"
              :step="1000000"
              :show-button="false"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.p_down_url") }}</span>
          <div class="form-ctl is-auto">
            <NInput v-model:value="wanForm.wan_download_url" />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.p_up_url") }}</span>
          <div class="form-ctl is-auto">
            <NInput v-model:value="wanForm.wan_upload_url" />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.p_latency_url") }}</span>
          <div class="form-ctl is-auto">
            <NInput v-model:value="wanForm.wan_latency_url" />
          </div>
        </div>
      </div>
      <p class="spt-hint">{{ t("speedtest.p_hint") }}</p>
      <div class="spt-foot-acts">
        <NButton @click="paramsOpen = false">
          {{ t("speedtest.close") }}
        </NButton>
        <NButton type="primary" :disabled="!wanCanSave" @click="saveWanConfig">
          {{ t("speedtest.p_save") }}
        </NButton>
      </div>
    </NModal>

    <!-- 弹窗 B iperf3 服务器 -->
    <NModal
      v-model:show="serverOpen"
      preset="card"
      :title="t('speedtest.s_title')"
      style="width: 560px"
      :mask-closable="false"
    >
      <div class="spt-state">
        <span class="spt-dot" :class="{ on: snapshot.server.running }"></span>
        <span>{{ serverState }}</span>
        <span v-if="snapshot.server.bind_ip" class="spt-meta">{{
          t("speedtest.s_bind", {
            iface: snapshot.server.iface,
            ip: snapshot.server.bind_ip,
            port: snapshot.server.port,
          })
        }}</span>
      </div>
      <div class="form-grid is-single">
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_iface") }}</span>
          <div class="form-ctl">
            <NSelect
              v-model:value="serverForm.iface"
              :options="ifaceOptions"
              :placeholder="t('speedtest.iface_ph')"
              :disabled="snapshot.server.running || ifaceOptions.length === 0"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_port") }}</span>
          <div class="form-ctl">
            <NInputNumber
              v-model:value="serverForm.port"
              :min="1024"
              :max="65535"
              :show-button="false"
              :disabled="snapshot.server.running"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.autostart") }}</span>
          <div class="form-ctl">
            <NSwitch
              v-model:value="serverForm.autostart"
              :disabled="snapshot.server.running"
            />
          </div>
        </div>
      </div>
      <p class="spt-hint">
        {{ t("speedtest.autostart_hint") }}
      </p>
      <p v-if="snapshot.server.last_error" class="spt-err">
        {{ snapshot.server.last_error }}
      </p>
      <p v-if="ifaceOptions.length === 0" class="spt-hint">
        {{ t("speedtest.no_iface") }}
      </p>
      <div class="spt-foot-acts">
        <NButton @click="serverOpen = false">
          {{ t("speedtest.close") }}
        </NButton>
        <NButton
          v-if="!snapshot.installed"
          type="primary"
          :loading="installing"
          :disabled="!snapshot.supported"
          @click="install"
        >
          {{ t("speedtest.install") }}
        </NButton>
        <NButton
          v-else-if="!snapshot.server.running"
          type="primary"
          :loading="serverBusy"
          :disabled="!serverCanStart"
          @click="startServer"
        >
          {{ t("speedtest.start_server") }}
        </NButton>
        <NButton v-else :loading="serverBusy" @click="stopServer">
          {{ t("speedtest.stop_server") }}
        </NButton>
      </div>
    </NModal>

    <!-- 弹窗 C iperf3 客户端 -->
    <NModal
      v-model:show="clientOpen"
      preset="card"
      :title="t('speedtest.c_title')"
      style="width: 560px"
      :mask-closable="false"
    >
      <div class="form-grid is-single">
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_host") }}</span>
          <div class="form-ctl">
            <NInput
              v-model:value="clientForm.host"
              :placeholder="t('speedtest.host_ph')"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_port") }}</span>
          <div class="form-ctl">
            <NInputNumber
              v-model:value="clientForm.port"
              :min="1"
              :max="65535"
              :show-button="false"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_duration") }}</span>
          <div class="form-ctl">
            <NInputNumber
              v-model:value="clientForm.duration_secs"
              :min="1"
              :max="60"
              :show-button="false"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_streams") }}</span>
          <div class="form-ctl">
            <NInputNumber
              v-model:value="clientForm.streams"
              :min="1"
              :max="16"
              :show-button="false"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_direction") }}</span>
          <div class="form-ctl">
            <NSelect
              v-model:value="clientForm.direction"
              :options="directionOptions"
            />
          </div>
        </div>
        <div class="form-row">
          <span class="form-label">{{ t("speedtest.field_bind") }}</span>
          <div class="form-ctl">
            <NSelect
              v-model:value="clientForm.bind_iface"
              :options="bindOptions"
            />
          </div>
        </div>
      </div>
      <p class="spt-hint">{{ t("speedtest.client_desc") }}</p>
      <div class="spt-foot-acts">
        <NButton @click="clientOpen = false">
          {{ t("speedtest.close") }}
        </NButton>
        <NButton
          type="primary"
          :loading="clientBusy"
          :disabled="!clientCanRun || !snapshot.installed"
          @click="runClient"
        >
          {{ t("speedtest.run_client") }}
        </NButton>
      </div>
    </NModal>
  </div>
</template>

<style scoped>
/* 读数砖：帧 f-t5 的 kv 行——五项横排、gap 40、标签 11 号 faint，
   数值 big 40/700 与 mid 26/650（字距 -0.02em / -0.01em），单位 12 号 mut。 */
.spt-last .pg-sec__body {
  /* 帧 f-t5 的读数砖整高 150：段头 44 + 段体 106，读数在段体里垂直居中。 */
  min-height: 106px;
  display: flex;
  flex-direction: column;
  justify-content: center;
}
.spt-kv {
  display: flex;
  align-items: flex-end;
  gap: 40px;
  flex-wrap: wrap;
}
.spt-kv .kv {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.spt-kv .k {
  font-size: 11px;
  line-height: 1.2;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.spt-kv .v {
  font-size: 19px;
  font-weight: 650;
  line-height: 1.1;
  color: var(--v0-txt, #161b23);
  font-variant-numeric: tabular-nums;
}
.spt-kv .v.is-big {
  font-size: 40px;
  font-weight: 700;
  letter-spacing: -0.02em;
  line-height: 1;
}
.spt-kv .v.is-mid {
  font-size: 26px;
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1;
}
.spt-kv .v.is-text {
  font-size: 19px;
  font-weight: 500;
  line-height: 1.1;
}
.spt-kv .unit {
  margin-left: 5px;
  font-size: 12px;
  font-weight: 500;
  color: var(--v0-mut, #6a7480);
}
.spt-empty {
  margin: 0;
  font-size: 12.5px;
  line-height: 18px;
  color: var(--v0-faint, #98a1ad);
}
.spt-err {
  margin: 10px 0 0;
  font-size: 12px;
  line-height: 18px;
  color: var(--v0-bad, #b91c1c);
  overflow-wrap: anywhere;
}
.spt-foot {
  margin: 10px 0 0;
  padding-top: 8px;
  border-top: 1px solid var(--v0-line2, #f1f4f8);
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-faint, #98a1ad);
}
.spt-meta {
  font-size: 11.5px;
  color: var(--v0-faint, #98a1ad);
  white-space: nowrap;
}
.spt-mono {
  font-family: var(--font-mono);
  font-size: var(--v0-fs-cap);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.spt-dim {
  color: var(--v0-mut, #6a7480);
}
.spt-num {
  font-size: var(--v0-fs-cap);
  color: var(--v0-mut, #6a7480);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
/* 段体里的段头动作：两枚文字链，与行内动作用同一套颜色 */
.pg-sec__act {
  display: flex;
  align-items: center;
  gap: 12px;
}
.pg-sec__act .list-act {
  font-size: 12px;
}
.pg-sec__act .list-act:disabled {
  color: var(--v0-faint, #98a1ad);
  cursor: not-allowed;
  text-decoration: none;
}
/* 弹窗里的状态行与脚注 */
.spt-state {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 32px;
  font-size: 12.5px;
  color: var(--v0-txt, #161b23);
}
.spt-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--v0-idle, #b9c2ce);
  flex: none;
}
.spt-dot.on {
  background: var(--v0-ok, #15803d);
}
.spt-hint {
  margin: 12px 0 0;
  font-size: 11.5px;
  line-height: 16px;
  color: var(--v0-faint, #98a1ad);
}
.spt-foot-acts {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 16px;
}
</style>
