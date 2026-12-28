<script lang="ts" setup>
import { computed, onMounted, onUnmounted, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  NAlert,
  NButton,
  NInput,
  NInputNumber,
  NSelect,
  NSwitch,
  useMessage,
} from "naive-ui";

import ListTable from "@/components/common/ListTable.vue";
import type { ListColumn } from "@/components/common/listTable";
import {
  get_wan_quality,
  probe_wan_quality,
  save_wan_quality,
  type WanQualitySample,
  type WanQualitySnapshot,
  type WanQualityTargetInput,
  type WanQualityTargetView,
} from "@/api/systemWanQuality";

interface TargetDraft {
  id: string;
  label: string;
  host: string;
  iface: string;
  enabled: boolean;
}

const { t, locale } = useI18n();
const message = useMessage();

const empty_snapshot = (): WanQualitySnapshot => ({
  enabled: false,
  interval_secs: 30,
  updated_at: null,
  targets: [],
  probe_available: false,
});

const snapshot = ref<WanQualitySnapshot>(empty_snapshot());
const draft = reactive<{
  enabled: boolean;
  interval_secs: number | null;
  targets: TargetDraft[];
}>({
  enabled: false,
  interval_secs: 30,
  targets: [],
});
const loading = ref(false);
const probing = ref(false);
const saving = ref(false);
const loadError = ref("");
const formError = ref("");
const historyId = ref("");
let timer: number | undefined;

const targets = computed(() => snapshot.value.targets);
const enabledTargets = computed(() =>
  targets.value.filter((item) => item.enabled),
);
const historyTarget = computed(
  () =>
    targets.value.find((item) => item.id === historyId.value) ??
    targets.value[0] ??
    null,
);
const historyOptions = computed(() =>
  targets.value.map((item) => ({ label: item.label, value: item.id })),
);
/* T5 D 段：最近记录 ≤5 条、时间在左。样本是 3 分钟一笔的环，取尾部 5 条倒序。 */
const historyRows = computed(() =>
  (historyTarget.value?.samples ?? []).slice(-5).reverse(),
);
/* 记录段的空态分两种现场：一个目标都没有（先说没目标，指到上面配置段），
 * 和目标在但没有样本（说这个目标还没采到）。同一句话糊两种现场会指错地方。 */
const historyEmptyTitle = computed(() =>
  targets.value.length
    ? t("wan_quality.history_empty")
    : t("wan_quality.no_targets"),
);
const historyEmptyHint = computed(() =>
  targets.value.length ? t("wan_quality.history_empty_hint") : "",
);
const canProbe = computed(
  () => snapshot.value.probe_available && enabledTargets.value.length > 0,
);
/* 动作区要写明代价：一轮 ICMP 对每个启用目标发一包，按目标数估个上界。 */
const probe_secs = computed(() =>
  Math.max(2, enabledTargets.value.length * 2),
);

/* 改动计数按字段与线上生效值逐个深比（N23 口径）：改回原值必须归零，
 * 不用 dirty 布尔——布尔会让「改完又改回来」永远停在脏态。目标按 id 对齐，
 * 新增 / 删除各计 1 项。 */
const changed_count = computed(() => {
  const snap = snapshot.value;
  let n = 0;
  if (draft.enabled !== snap.enabled) n += 1;
  if ((draft.interval_secs ?? 0) !== snap.interval_secs) n += 1;
  const byId = new Map(snap.targets.map((item) => [item.id, item]));
  const seen = new Set<string>();
  for (const item of draft.targets) {
    if (!item.id) {
      n += 1;
      continue;
    }
    seen.add(item.id);
    const base = byId.get(item.id);
    if (!base) {
      n += 1;
      continue;
    }
    if (item.label.trim() !== base.label) n += 1;
    if (item.host.trim() !== base.host) n += 1;
    if ((item.iface || "").trim() !== (base.iface || "")) n += 1;
    if (item.enabled !== base.enabled) n += 1;
  }
  for (const id of byId.keys()) if (!seen.has(id)) n += 1;
  return n;
});

/* 窄档收列（CONTROLS §3-14）：1152 下 9 列会把名称压到 105px。收掉「接口」与
 * 「抖动」两列——接口在配置段里逐行都写（留空即系统路由），抖动是三个读数里最次要的。 */
const narrow = ref(false);
function sync_narrow() {
  narrow.value = window.innerWidth < 1520;
}

const now_cols = computed<ListColumn[]>(() => {
  const cols: ListColumn[] = [
    { key: "name", label: t("wan_quality.target_name"), w: "minmax(0,1.2fr)" },
    { key: "host", label: t("wan_quality.target_host"), w: "minmax(0,1.5fr)" },
  ];
  if (!narrow.value)
    cols.push({ key: "iface", label: t("wan_quality.target_iface"), w: "120px" });
  cols.push(
    { key: "status", label: t("wan_quality.status"), w: "112px" },
    {
      key: "rtt",
      label: t("wan_quality.latency"),
      w: "96px",
      align: "right",
    },
    { key: "loss", label: t("wan_quality.loss"), w: "88px", align: "right" },
  );
  if (!narrow.value)
    cols.push({
      key: "jitter",
      label: t("wan_quality.jitter"),
      w: "96px",
      align: "right",
    });
  cols.push(
    { key: "spark", label: t("wan_quality.trend"), w: "142px" },
    {
      key: "seen",
      label: t("wan_quality.latest"),
      w: "132px",
      align: "right",
    },
  );
  return cols;
});

const edit_cols = computed<ListColumn[]>(() => [
  { key: "name", label: t("wan_quality.target_name"), w: "minmax(0,1fr)" },
  { key: "host", label: t("wan_quality.target_host"), w: "minmax(0,1.3fr)" },
  { key: "iface", label: t("wan_quality.target_iface"), w: "minmax(0,1fr)" },
  { key: "on", label: t("wan_quality.target_on"), w: "64px", align: "right" },
  {
    key: "act",
    label: t("wan_quality.target_actions"),
    w: "64px",
    align: "right",
  },
]);

const hist_cols = computed<ListColumn[]>(() => [
  { key: "time", label: t("wan_quality.time"), w: "160px" },
  { key: "sent", label: t("wan_quality.sent"), w: "80px", align: "right" },
  {
    key: "received",
    label: t("wan_quality.received"),
    w: "80px",
    align: "right",
  },
  { key: "loss", label: t("wan_quality.loss"), w: "88px", align: "right" },
  { key: "avg", label: t("wan_quality.avg"), w: "96px", align: "right" },
  { key: "min", label: t("wan_quality.min"), w: "96px", align: "right" },
  { key: "max", label: t("wan_quality.max"), w: "96px", align: "right" },
  { key: "jitter", label: t("wan_quality.jitter"), w: "96px", align: "right" },
]);

onMounted(() => {
  sync_narrow();
  window.addEventListener("resize", sync_narrow);
  load();
  timer = window.setInterval(() => {
    if (!document.hidden) load(true);
  }, 30000);
});

onUnmounted(() => {
  window.removeEventListener("resize", sync_narrow);
  if (timer !== undefined) window.clearInterval(timer);
});

async function load(silent = false) {
  if (!silent) loading.value = true;
  loadError.value = "";
  try {
    const data = await get_wan_quality();
    snapshot.value = data;
    /* 有未保存改动时不拿轮询结果覆盖输入框（每 30 秒一次轮询会把正在编辑的字吞掉）。 */
    if (!silent || changed_count.value === 0) apply_draft(data);
    if (
      !historyId.value ||
      !data.targets.some((item) => item.id === historyId.value)
    ) {
      historyId.value = data.targets[0]?.id ?? "";
    }
  } catch (err: any) {
    if (!silent)
      loadError.value = error_text(err) || t("wan_quality.load_failed");
  } finally {
    if (!silent) loading.value = false;
  }
}

function apply_draft(data: WanQualitySnapshot) {
  draft.enabled = data.enabled;
  draft.interval_secs = data.interval_secs;
  draft.targets = data.targets.map((item) => ({
    id: item.id,
    label: item.label,
    host: item.host,
    iface: item.iface,
    enabled: item.enabled,
  }));
}

function error_text(err: any): string {
  const data = err?.response?.data;
  return data?.message || data?.msg || data?.error || err?.message || "";
}

function discard() {
  apply_draft(snapshot.value);
  formError.value = "";
}

function add_target() {
  if (draft.targets.length >= 8) {
    formError.value = t("wan_quality.max_targets");
    return;
  }
  draft.targets.push({ id: "", label: "", host: "", iface: "", enabled: true });
  formError.value = "";
}

function remove_target(index: number) {
  draft.targets.splice(index, 1);
  formError.value = "";
}

function pick_target(key: string) {
  historyId.value = key;
}

function validate(): boolean {
  formError.value = "";
  const interval = draft.interval_secs;
  if (
    interval === null ||
    !Number.isInteger(interval) ||
    interval < 5 ||
    interval > 300
  ) {
    formError.value = t("wan_quality.invalid_interval");
    return false;
  }
  if (draft.targets.length > 8) {
    formError.value = t("wan_quality.max_targets");
    return false;
  }
  const ids = new Set<string>();
  for (const item of draft.targets) {
    if (!item.label.trim() || !item.host.trim()) {
      formError.value = t("wan_quality.invalid_target");
      return false;
    }
    if (item.id && ids.has(item.id)) {
      formError.value = t("wan_quality.duplicate_id");
      return false;
    }
    if (item.id) ids.add(item.id);
  }
  return true;
}

async function save() {
  if (!validate()) return;
  saving.value = true;
  try {
    const payload = {
      enabled: draft.enabled,
      interval_secs: draft.interval_secs as number,
      targets: draft.targets.map<WanQualityTargetInput>((item) => ({
        id: item.id || null,
        label: item.label.trim(),
        host: item.host.trim(),
        iface: item.iface.trim() || null,
        enabled: item.enabled,
      })),
    };
    const data = await save_wan_quality(payload);
    snapshot.value = data;
    apply_draft(data);
    message.success(t("wan_quality.save_ok"));
  } catch (err: any) {
    formError.value = error_text(err) || t("wan_quality.save_failed");
  } finally {
    saving.value = false;
  }
}

async function probe() {
  if (!canProbe.value) return;
  probing.value = true;
  try {
    const data = await probe_wan_quality();
    snapshot.value = data;
    if (changed_count.value === 0) apply_draft(data);
    message.success(t("wan_quality.probe_ok"));
  } catch (err: any) {
    message.error(error_text(err) || t("wan_quality.probe_failed"));
  } finally {
    probing.value = false;
  }
}

/* 状态不用胶囊：行内色点 + 文字（v0-list.css 的 .list-st）。一列胶囊会把表右缘变成色块。 */
function status_class(target: WanQualityTargetView): string {
  if (!snapshot.value.enabled || !target.enabled) return "is-off";
  if (target.latest?.loss_pct != null) {
    if (target.latest.loss_pct >= 100) return "is-bad";
    if (target.latest.loss_pct > 0) return "is-warn";
    return "";
  }
  return target.last_error ? "is-bad" : "is-off";
}

function status_label(target: WanQualityTargetView): string {
  if (!snapshot.value.enabled || !target.enabled)
    return t("wan_quality.disabled");
  if (target.latest?.loss_pct != null) {
    if (target.latest.loss_pct >= 100) return t("wan_quality.unreachable");
    if (target.latest.loss_pct > 0) return t("wan_quality.degraded");
    return t("wan_quality.healthy");
  }
  return target.last_error
    ? t("wan_quality.unreachable")
    : t("wan_quality.wait_probe");
}

function format_time(sec: number | null | undefined): string {
  if (!sec) return "—";
  const lang = locale.value.startsWith("zh") ? "zh-CN" : "en-US";
  return new Intl.DateTimeFormat(lang, {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(new Date(sec * 1000));
}

function format_ms(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(2)} ${t("wan_quality.ms")}`;
}

function format_loss(value: number | null | undefined): string {
  if (value === null || value === undefined) return "—";
  return `${value.toFixed(1)}%`;
}

function iface_text(target: WanQualityTargetView): string {
  return target.iface || t("wan_quality.target_iface_ph");
}

/* 趋势是行内迷你柱：高度=延迟、颜色=丢包（10 笔，约 5 分钟）。不把每个目标做成一张卡——
 * 8 个目标就是 8 张卡，页高翻三倍且首屏看不到配置。 */
function spark(target: WanQualityTargetView) {
  const samples = target.samples.slice(-10);
  const values = samples
    .map((item) => item.rtt_avg_ms)
    .filter((item): item is number => item !== null);
  const max = Math.max(...values, 1);
  return samples.map((item: WanQualitySample) => ({
    key: item.ts,
    h: item.rtt_avg_ms === null ? 3 : 4 + Math.round((item.rtt_avg_ms / max) * 12),
    tone:
      item.loss_pct >= 100 ? "is-bad" : item.loss_pct > 0 ? "is-warn" : "",
    title: `${format_time(item.ts)} · ${format_loss(item.loss_pct)} · ${format_ms(item.rtt_avg_ms)}`,
  }));
}
</script>

<template>
  <div class="pg-page wq-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("wan_quality.title") }}</h1>
        <div class="pg-lede">{{ t("wan_quality.lede") }}</div>
      </div>
      <div class="pg-actions">
        <n-button quaternary :disabled="loading || probing" @click="load()">
          {{ t("wan_quality.refresh") }}
        </n-button>
        <div class="save-line" :data-on="String(changed_count > 0)">
          <span class="save-line__t">{{
            changed_count
              ? t("wan_quality.dirty_n", { n: changed_count })
              : t("wan_quality.saved_none")
          }}</span>
          <n-button
            quaternary
            :disabled="saving || changed_count === 0"
            @click="discard"
          >
            {{ t("wan_quality.discard") }}
          </n-button>
          <n-button
            type="primary"
            :loading="saving"
            :disabled="changed_count === 0"
            @click="save"
          >
            {{ saving ? t("wan_quality.saving") : t("wan_quality.save") }}
          </n-button>
        </div>
      </div>
    </div>

    <n-alert v-if="loadError" type="error" class="wq-alert">
      {{ loadError }}
    </n-alert>
    <n-alert v-if="!snapshot.probe_available" type="warning" class="wq-alert">
      {{ t("wan_quality.ping_off") }}
    </n-alert>

    <!-- A 现场读数：四项，取不到写「—」不写 0 -->
    <div class="pg-stats">
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M3 12h4l3-7 4 14 3-7h4" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.enabled") }}</span>
        </div>
        <div class="v wq-ell">
          {{ snapshot.enabled ? t("wan_quality.on") : t("wan_quality.off") }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="8" />
              <path d="M12 7v5l3 2" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.interval") }}</span>
        </div>
        <div class="v">{{ snapshot.interval_secs }}</div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="3" />
              <circle cx="12" cy="12" r="7" />
              <circle cx="12" cy="12" r="11" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.targets") }}</span>
        </div>
        <div class="v wq-ell">
          {{ enabledTargets.length }} / {{ targets.length }}
        </div>
      </div>
      <div class="pg-stat">
        <div class="tp">
          <span class="ico">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 4v6" />
              <path d="M6 10h12" />
              <path d="M5 14h14v6H5z" />
            </svg>
          </span>
          <span class="k">{{ t("wan_quality.updated") }}</span>
        </div>
        <div class="v wq-ell">
          {{
            snapshot.updated_at
              ? format_time(snapshot.updated_at)
              : t("wan_quality.never")
          }}
        </div>
      </div>
    </div>

    <!-- A2 目标现状：一行一个目标；点一行把它带到下面的最近记录 -->
    <section class="pg-sec pg-sec--panel wq-now">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_now") }}
        <span class="pg-note">{{ t("wan_quality.now_note") }}</span>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="now_cols"
          :rows="targets"
          density="line"
          :selected="historyId"
          :loading="loading"
          :row-key="(row: any) => row.id"
          :empty-title="t('wan_quality.no_targets')"
          :empty-hint="t('wan_quality.no_targets_hint')"
          @select="pick_target"
        >
          <template #cell-name="{ row }">
            <span class="wq-name">{{ row.label }}</span>
          </template>
          <template #cell-host="{ row }">
            <span class="wq-mono">{{ row.host }}</span>
          </template>
          <template #cell-iface="{ row }">
            <span class="wq-dim">{{ iface_text(row) }}</span>
          </template>
          <template #cell-status="{ row }">
            <span class="list-st" :class="status_class(row)">
              {{ status_label(row) }}
            </span>
          </template>
          <template #cell-rtt="{ row }">
            {{ format_ms(row.latest?.rtt_avg_ms) }}
          </template>
          <template #cell-loss="{ row }">
            {{ format_loss(row.latest?.loss_pct) }}
          </template>
          <template #cell-jitter="{ row }">
            {{ format_ms(row.latest?.jitter_ms) }}
          </template>
          <template #cell-spark="{ row }">
            <div class="wq-spark" :title="t('wan_quality.trend_hint')">
              <span
                v-for="bar in spark(row)"
                :key="bar.key"
                class="wq-spark__b"
                :class="bar.tone"
                :style="{ height: `${bar.h}px` }"
                :title="bar.title"
              />
              <span v-if="!row.samples.length" class="wq-spark__none">—</span>
            </div>
          </template>
          <template #cell-seen="{ row }">
            <span class="wq-dim">{{ format_time(row.latest?.ts) }}</span>
          </template>
        </ListTable>
      </div>
    </section>

    <!-- B 配置卡：一组参数改完才生效，保存线在页头 -->
    <section class="pg-sec pg-sec--panel wq-cfg">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_cfg") }}
        <span class="pg-note">{{ t("wan_quality.cfg_note") }}</span>
        <div class="pg-sec__act">
          <span v-if="changed_count" class="list-chip is-on" data-tone="dirty">
            {{ t("wan_quality.dirty_n", { n: changed_count }) }}
          </span>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="form-grid">
          <div class="form-row">
            <span class="form-label">{{ t("wan_quality.enabled") }}</span>
            <div class="form-ctl">
              <n-switch v-model:value="draft.enabled" />
            </div>
            <span class="form-hint">{{ t("wan_quality.enabled_hint") }}</span>
          </div>
          <div class="form-row">
            <span class="form-label">{{ t("wan_quality.interval") }}</span>
            <div class="form-ctl">
              <n-input-number
                v-model:value="draft.interval_secs"
                :min="5"
                :max="300"
                :show-button="false"
              />
            </div>
            <span class="form-hint">{{ t("wan_quality.interval_hint") }}</span>
          </div>
        </div>

        <div class="form-group">
          {{ t("wan_quality.targets") }}
          <span class="form-group__act">
            <button
              type="button"
              class="list-act"
              :disabled="draft.targets.length >= 8"
              @click="add_target"
            >
              {{ t("wan_quality.add_target") }}
            </button>
          </span>
        </div>

        <ListTable
          class="wq-tgt"
          :cols="edit_cols"
          :rows="draft.targets"
          density="line"
          :row-key="(row: any, i: number) => row.id || `new-${i}`"
          :empty-title="t('wan_quality.no_targets')"
          :empty-hint="t('wan_quality.targets_hint')"
        >
          <template #cell-name="{ row }">
            <n-input
              v-model:value="row.label"
              :placeholder="t('wan_quality.target_name')"
              maxlength="32"
            />
          </template>
          <template #cell-host="{ row }">
            <n-input
              v-model:value="row.host"
              :placeholder="t('wan_quality.target_host')"
              maxlength="253"
            />
          </template>
          <template #cell-iface="{ row }">
            <n-input
              v-model:value="row.iface"
              :placeholder="t('wan_quality.target_iface_ph')"
            />
          </template>
          <template #cell-on="{ row }">
            <n-switch v-model:value="row.enabled" />
          </template>
          <template #cell-act="{ row, index }">
            <button
              type="button"
              class="list-act is-danger"
              @click="remove_target(index)"
            >
              {{ t("wan_quality.remove") }}
            </button>
          </template>
        </ListTable>
        <div v-if="formError" class="wq-msg">{{ formError }}</div>
      </div>
    </section>

    <!-- C 动作区：一处出口 + 写明代价 -->
    <section class="pg-sec pg-sec--panel wq-actsec">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_probe") }}
        <div class="pg-sec__act">
          <button
            type="button"
            class="list-act"
            :disabled="!canProbe || probing"
            @click="probe"
          >
            {{ probing ? t("wan_quality.probing") : t("wan_quality.probe") }}
          </button>
        </div>
      </div>
      <div class="pg-sec__body">
        <div class="wq-act">
          <span class="wq-act__t">
            {{
              canProbe
                ? t("wan_quality.probe_note", {
                    n: enabledTargets.length,
                    secs: probe_secs,
                  })
                : t("wan_quality.probe_none")
            }}
          </span>
          <span v-if="historyTarget" class="wq-dim wq-act__r">{{
            t("wan_quality.samples_n", { n: historyTarget.samples.length })
          }}</span>
        </div>
        <div
          v-if="historyTarget?.last_error"
          class="wq-msg"
        >
          {{ t("wan_quality.error") }} · {{ historyTarget.last_error }}
        </div>
      </div>
    </section>

    <!-- D 最近记录：≤5 条、时间在左 -->
    <section class="pg-sec pg-sec--panel wq-hist">
      <div class="pg-sec__head">
        {{ t("wan_quality.section_history") }}
        <span class="pg-note">{{ t("wan_quality.history_note", {
          secs: snapshot.interval_secs,
        }) }}</span>
        <div class="pg-sec__act">
          <n-select
            v-if="historyOptions.length"
            v-model:value="historyId"
            :options="historyOptions"
            :placeholder="t('wan_quality.history_target')"
            class="wq-hist-pick"
          />
        </div>
      </div>
      <div class="pg-sec__body is-flush">
        <ListTable
          :cols="hist_cols"
          :rows="historyRows"
          density="compact"
          :row-key="(row: any) => String(row.ts)"
          :empty-title="historyEmptyTitle"
          :empty-hint="historyEmptyHint"
        >
          <template #cell-time="{ row }">
            <span class="wq-mono">{{ format_time(row.ts) }}</span>
          </template>
          <template #cell-sent="{ row }">{{ row.sent }}</template>
          <template #cell-received="{ row }">{{ row.received }}</template>
          <template #cell-loss="{ row }">{{ format_loss(row.loss_pct) }}</template>
          <template #cell-avg="{ row }">{{ format_ms(row.rtt_avg_ms) }}</template>
          <template #cell-min="{ row }">{{ format_ms(row.rtt_min_ms) }}</template>
          <template #cell-max="{ row }">{{ format_ms(row.rtt_max_ms) }}</template>
          <template #cell-jitter="{ row }">
            {{ format_ms(row.jitter_ms) }}
          </template>
        </ListTable>
      </div>
    </section>
  </div>
</template>

<style scoped>
.wq-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}

.wq-page > * {
  flex: 0 0 auto;
}

.wq-alert {
  margin: 0;
}

/* 段体 flush：段体内的行表不再自带边框圆角（砖套砖），框由段体自己给。 */
.wq-page :deep(.list-table) {
  border: 0;
  border-radius: 0;
  background: transparent;
}

.wq-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--v0-txt, #161b23);
}

.wq-mono {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12.5px;
}

.wq-dim {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  color: var(--v0-mut, #6a7480);
}

.wq-ell {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 行内迷你柱：只有高度与颜色两件事，不给坐标轴（它不是图表，是一行的趋势缩略）。 */
.wq-spark {
  display: flex;
  align-items: flex-end;
  gap: 2px;
  height: 18px;
}

.wq-spark__b {
  flex: 1 1 0;
  min-width: 2px;
  border-radius: 1px;
  background: var(--v0-ok, #15803d);
}

.wq-spark__b.is-warn {
  background: var(--v0-warn, #b45309);
}

.wq-spark__b.is-bad {
  background: var(--v0-bad, #b91c1c);
}

.wq-spark__none {
  font-size: 12px;
  color: var(--v0-faint, #98a1ad);
}

/* 目标编辑行：56 高的行里放 40 高输入框，与字段行控件同档。 */
.wq-tgt :deep(.n-input) {
  height: 40px;
  box-sizing: border-box;
}

.wq-tgt :deep(.n-input .n-input__input-el) {
  font-size: 12.5px;
}

.wq-tgt :deep(.list-row) {
  cursor: default;
}

.wq-act {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 28px;
}

.wq-act__t {
  min-width: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--v0-mut, #6a7480);
}

.wq-act__r {
  margin-left: auto;
}

.wq-msg {
  margin-top: 8px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--v0-bad, #b91c1c);
}

.wq-hist-pick {
  width: 200px;
}
</style>
