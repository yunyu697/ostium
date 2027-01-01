<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { useRouter } from "vue-router";
import {
  disable_app,
  get_app_connection,
  get_app_impact,
  reenable_app,
  uninstall_app,
  type AppConnection,
  type AppImpact,
  type AppSummary,
  type AppKind,
} from "@/api/apps";
import { capabilitiesOf } from "@/apps/capabilities";
import {
  egressState,
  entryPorts,
  entryState,
  formatBytes,
  formatCpu,
  formatUptime,
  wiringWarns,
  type EgressState,
} from "@/lib/apps/format";
import { orderApps } from "@/lib/apps/order";
import { useAppsCatalog } from "@/stores/apps_catalog";
import AppDrawer from "@/components/apps/AppDrawer.vue";
import AppMark from "@/components/apps/AppMark.vue";
import PortOwnerCard from "@/components/apps/PortOwnerCard.vue";
import ServiceAppsCard from "@/components/platform/ServiceAppsCard.vue";
import PageFresh from "@/components/layout/PageFresh.vue";
import { appRouteOf } from "@/router/navigation";

const { t } = useI18n();
const message = useMessage();
const router = useRouter();
const catalog = useAppsCatalog();

const fallback = computed<AppSummary[]>(() => [
  {
    kind: "mihomo",
    name: "mihomo",
    summary: t("apps.summary_proxy"),
    configured: false,
    ready: false,
    enabled: false,
    running: false,
    minimal: [],
    probes: [],
  },
  {
    kind: "sing-box",
    name: "sing-box",
    summary: t("apps.summary_proxy"),
    configured: false,
    ready: false,
    enabled: false,
    running: false,
    minimal: [],
    probes: [],
  },
  {
    kind: "tailscale",
    name: "Tailscale",
    summary: t("apps.summary_mesh"),
    configured: false,
    ready: false,
    enabled: false,
    running: false,
    minimal: [],
    probes: [],
  },
  {
    kind: "zerotier",
    name: "ZeroTier",
    summary: t("apps.summary_mesh"),
    configured: false,
    ready: false,
    enabled: false,
    running: false,
    minimal: [],
    probes: [],
  },
]);

const apps = ref<AppSummary[]>(fallback.value);
// 顺序规则固定在 lib/apps/order：英文按首字母、中文按拼音，中文排在英文之后。
const ordered = computed(() => orderApps(apps.value));

// 版本串里只有版本号有用，整串塞进 title
const shortVersion = (v?: string | null) => {
  const hit = (v ?? "").match(/\bv?\d+\.\d+\.\d+\b/);
  return hit ? hit[0] : (v ?? "");
};
const loading = ref(false);
const open = ref(false);
const current = ref<AppKind>("mihomo");
const pending = ref<Record<string, boolean>>({});

/**
 * 五态。运行态压过一切；再看装没装、启用没。
 * 判定只认二进制：装过才有「已启用 / 已停用」；没装时按有没有配置文件分成两种——
 * 「未安装」什么都没有，「未安装 · 已配置」是只剩一份配置，单独给一个只清配置的入口。
 * ready 只影响提示，不单独成为一个态——启用但配置缺字段仍然是「已启用 · 未运行」。
 */
type Phase = "running" | "enabled" | "stopped" | "residual" | "absent";
function phaseOf(app: AppSummary): Phase {
  if (app.running) return "running";
  if (!app.installed) return app.configured ? "residual" : "absent";
  if (app.enabled) return "enabled";
  return "stopped";
}
const phaseLabel = (p: Phase) => t(`apps.state_${p}`);
const phaseClass = (p: Phase) => `is-${p}`;

/** 摘要按 kind 走本地化；缺 key 时退回后端文案，不显示 key 本身。 */
function summaryText(app: AppSummary): string {
  const key = `apps.summary_${app.kind.replace(/-/g, "_")}`;
  const text = t(key);
  return text === key ? app.summary : text;
}

/** 能力标签：按能力表分叉，不按 kind 写 if。 */
function capLabels(app: AppSummary): string[] {
  const c = capabilitiesOf(app.kind);
  const out: string[] = [];
  if (c.proxy) out.push(t("apps.cap_proxy"));
  if (c.tun) out.push(t("apps.cap_tun"));
  if (c.clashSubscription) out.push(t("apps.cap_subscription"));
  if (c.insight) out.push(t("apps.cap_insight"));
  if (c.mesh) out.push(t("apps.cap_mesh"));
  return out;
}

/**
 * 资源只读运行态；没运行就明确说「未运行」，不拿 0 冒充。
 *
 * 平台应用（AdGuard / Mosquitto / Docker）由系统服务跑，面板不采它们的
 * CPU/内存计数，`resource` 恒为 null。运行中却没有资源行时必须写「未采集」——
 * 之前一律落「未运行」，同一张卡上就出现「资源 未运行 / 入口 3000 在听」的自相矛盾。
 */
function resourceText(app: AppSummary): string {
  const r = app.resource;
  if (!app.running) return t("apps.resource_idle");
  if (!r) return t("apps.resource_uncollected");
  return t("apps.resource_line", {
    mem: formatBytes(r.memory_bytes),
    cpu: formatCpu(r.cpu_nsec),
    up: formatUptime(r.uptime_secs),
  });
}

/**
 * 接线概览拆两侧：入口是「谁在听」，出口是「从哪出」。
 *
 * 引用条数只回答「谁指着我」，回答不了「我有没有真的在听、出得去」，
 * 所以它单独一栏，不再顶替接线。
 */
function referenceText(app: AppSummary): string {
  const i = impacts.value[app.kind];
  if (!i) return impactLoading.value ? t("apps.wiring_loading") : "—";
  if (i.total === 0) return t("apps.wiring_none");
  return t("apps.wiring_line", {
    flow: i.flows.length,
    dst: i.dst_ips.length,
    nat: i.static_nat4.length,
  });
}

function connOf(app: AppSummary): AppConnection | undefined {
  return connections.value[app.kind] ?? undefined;
}

/** 入口：真实监听地址 + 绑定面；读不到 `ss` 就说读不到。 */
function entryText(app: AppSummary): string {
  const conn = connOf(app);
  if (!conn) return impactLoading.value ? t("apps.wiring_loading") : "—";
  const state = entryState(conn.entry.items, conn.entry.probe, app.running);
  if (state === "unknown") return t("apps.entry_unknown");
  if (state === "idle") return t("apps.entry_idle");
  if (state === "silent") return t("apps.entry_silent");
  // 按端口归并：同一端口 tcp+udp 只写一次，多网卡绑定合成一条，避免刷出一整行地址。
  const { ports, hidden } = entryPorts(conn.entry.items, 3);
  const parts = ports.map((p) => `${p.port} ${p.protos.join("+")}`);
  if (hidden > 0) parts.push(t("apps.entry_more", { n: hidden }));
  const tail =
    state === "exposed" ? t("apps.scope_all") : t("apps.scope_loopback");
  return `${parts.join("、")} · ${tail}`;
}

/** 出口：接线行指向的网卡与它的真实状态；非出口应用明确写「不参与出口」。 */
const EGRESS_LABEL: Record<EgressState, string> = {
  none: "apps.egress_none",
  unknown: "apps.egress_unknown",
  ok: "apps.egress_ok",
  missing: "apps.egress_missing",
  down: "apps.egress_down",
  detached: "apps.egress_detached",
  degraded: "apps.egress_degraded",
  disabled: "apps.egress_disabled",
};

function egressText(app: AppSummary): string {
  const conn = connOf(app);
  if (!conn) return impactLoading.value ? t("apps.wiring_loading") : "—";
  const state = egressState(conn.egress);
  if (state === "none") return t("apps.egress_none");
  if (state === "unknown") return t("apps.egress_unknown");
  const iface = conn.egress.iface || "—";
  return `${iface} · ${t(EGRESS_LABEL[state])}`;
}

/** 入口与出口各自判定告警，不做「一处坏两行黄」的连带染色。 */
function entryWarn(app: AppSummary): boolean {
  const conn = connOf(app);
  if (!conn) return false;
  const entry = entryState(conn.entry.items, conn.entry.probe, app.running);
  return wiringWarns(entry, "none");
}

function egressWarn(app: AppSummary): boolean {
  const conn = connOf(app);
  if (!conn) return false;
  return wiringWarns("unknown", egressState(conn.egress));
}

const impacts = ref<Record<string, AppImpact | null>>({});
const connections = ref<Record<string, AppConnection | null>>({});
const impactLoading = ref(false);

async function loadImpacts() {
  impactLoading.value = true;
  try {
    const pairs = await Promise.all(
      ordered.value.map(async (app) => {
        try {
          return [app.kind, await get_app_impact(app.kind as AppKind)] as const;
        } catch {
          // 影响面读不到不影响卡片本身；引用栏显示「—」，不猜 0
          return [app.kind, null] as const;
        }
      }),
    );
    impacts.value = Object.fromEntries(pairs);
  } finally {
    impactLoading.value = false;
  }
}

async function loadConnections() {
  const pairs = await Promise.all(
    ordered.value.map(async (app) => {
      try {
        return [
          app.kind,
          await get_app_connection(app.kind as AppKind),
        ] as const;
      } catch {
        // 读不到的卡片写「读不到」，不假装「没监听、没出口」
        return [app.kind, null] as const;
      }
    }),
  );
  connections.value = Object.fromEntries(pairs);
}

async function reload() {
  loading.value = true;
  try {
    // 目录只有一份：这里刷完，侧边栏的孩子跟着一起变
    await catalog.LOAD(true);
    // 只有真拿到服务端结果才替换兜底，后端不在时继续用兜底清单撑页面
    if (catalog.loaded) apps.value = catalog.apps;
  } finally {
    loading.value = false;
  }
  await loadImpacts();
  await loadConnections();
}

function configure(kind: string) {
  current.value = kind as AppKind;
  open.value = true;
}

/** 设置落点在 `APP_ROUTE` 一张表里（四个核心应用走 AppDetail，AdGuard / Mosquitto /
 *  Docker 走各自功能页）。表里查不到就不出按钮——宁可少一个入口，也不留点了不动的按钮。 */
function openSettings(kind: string) {
  const name = appRouteOf(kind);
  if (name) router.push({ name });
}

// 停用、卸载、清残留配置都要过一次确认；重新启用是安全的，直接做。
const confirmKind = ref<"disable" | "uninstall" | "purge" | null>(null);
const confirmApp = ref<AppSummary | null>(null);
/** 停用前先问后端「谁正指着它」，把会一起置灰的东西摆出来。 */
const impact = ref<AppImpact | null>(null);

async function askDisable(app: AppSummary) {
  confirmApp.value = app;
  confirmKind.value = "disable";
  impact.value = null;
  try {
    impact.value = await get_app_impact(app.kind as AppKind);
  } catch {
    // 拿不到影响面就不显示清单，但不拦着停用本身
    impact.value = null;
  }
}
function askUninstall(app: AppSummary) {
  confirmApp.value = app;
  confirmKind.value = "uninstall";
  impact.value = null;
}
/** 没装、但留着一份配置：只清这份残留，不叫「卸载」——没有可卸的东西 */
function askPurge(app: AppSummary) {
  confirmApp.value = app;
  confirmKind.value = "purge";
  impact.value = null;
}
function closeConfirm() {
  confirmKind.value = null;
  confirmApp.value = null;
  impact.value = null;
}

const impactItems = computed(() => {
  const i = impact.value;
  if (!i) return [];
  return [...i.flows, ...i.dst_ips, ...i.static_nat4];
});

async function run(kind: string, todo: () => Promise<unknown>, okText: string) {
  pending.value[kind] = true;
  try {
    await todo();
    message.success(okText);
    closeConfirm();
    await reload();
  } catch (e: any) {
    const msg = e?.response?.data ?? e?.message ?? String(e);
    message.error(
      t("apps.action_failed", {
        msg: typeof msg === "string" ? msg : JSON.stringify(msg),
      }),
    );
  } finally {
    pending.value[kind] = false;
  }
}

const doDisable = (app: AppSummary) =>
  run(
    app.kind,
    async () => {
      const report = await disable_app(app.kind as AppKind);
      const n = report?.impact?.disabled ?? 0;
      if (n > 0) message.success(t("apps.disabled_impact_ok", { n }));
    },
    t("apps.disabled_ok"),
  );
const doReenable = (app: AppSummary) =>
  run(
    app.kind,
    async () => {
      const report = await reenable_app(app.kind as AppKind);
      const n = report?.impact_pending ?? 0;
      if (n > 0) message.info(t("apps.impact_pending", { n }));
    },
    t("apps.reenabled_ok"),
  );
const doUninstall = (app: AppSummary) =>
  run(
    app.kind,
    () => uninstall_app(app.kind as AppKind),
    t("apps.uninstalled_ok"),
  );
/** 走的还是卸载接口：它删的就是应用自己的目录（配置、原件、state），本来没有二进制 */
const doPurge = (app: AppSummary) =>
  run(app.kind, () => uninstall_app(app.kind as AppKind), t("apps.purged_ok"));

onMounted(reload);
</script>

<template>
  <n-flex vertical class="pg-page apps-page">
    <div class="pg-head">
      <div>
        <h1 class="pg-title">{{ t("apps.page_title") }}</h1>
        <div class="pg-lede">{{ t("apps.page_subtitle") }}</div>
      </div>
      <PageFresh @refresh="reload" />
    </div>

    <n-spin v-if="loading" :description="t('common.loading')" />

    <n-grid x-gap="16" y-gap="16" cols="1 720:2">
      <n-grid-item v-for="app in ordered" :key="app.kind" style="display: flex">
        <div class="app-card">
          <div class="app-head">
            <span class="app-avatar"><AppMark :kind="app.kind" /></span>
            <div class="app-title">
              <strong>{{ app.name }}</strong>
            </div>
            <span class="app-spacer" />
            <span class="app-state-chip" :class="phaseClass(phaseOf(app))">
              {{ phaseLabel(phaseOf(app)) }}
            </span>
          </div>

          <div class="app-meta">
            <span>{{ t("apps.version") }}</span>
            <b :title="app.version ?? ''">
              {{
                app.version ? shortVersion(app.version) : t("apps.default_off")
              }}
            </b>
          </div>

          <p class="app-description">{{ summaryText(app) }}</p>

          <div v-if="capLabels(app).length" class="app-tags">
            <span v-for="cap in capLabels(app)" :key="cap" class="app-chip">
              {{ cap }}
            </span>
          </div>

          <div class="app-facts">
            <div class="app-fact">
              <span class="app-fact-key">{{ t("apps.resource") }}</span>
              <span class="app-fact-val">{{ resourceText(app) }}</span>
            </div>
            <div class="app-fact" :class="{ 'app-fact--warn': entryWarn(app) }">
              <span class="app-fact-key">{{ t("apps.entry") }}</span>
              <span class="app-fact-val">{{ entryText(app) }}</span>
            </div>
            <div
              class="app-fact"
              :class="{ 'app-fact--warn': egressWarn(app) }"
            >
              <span class="app-fact-key">{{ t("apps.egress") }}</span>
              <span class="app-fact-val">{{ egressText(app) }}</span>
            </div>
            <div class="app-fact">
              <span class="app-fact-key">{{ t("apps.references") }}</span>
              <span class="app-fact-val">{{ referenceText(app) }}</span>
            </div>
          </div>

          <div class="app-foot">
            <n-button
              v-if="phaseOf(app) === 'absent' || phaseOf(app) === 'residual'"
              size="small"
              class="app-btn"
              type="primary"
              @click="configure(app.kind)"
            >
              {{ t("apps.act_enable") }}
            </n-button>

            <n-button
              v-else-if="phaseOf(app) === 'stopped'"
              size="small"
              class="app-btn"
              type="primary"
              :loading="pending[app.kind]"
              @click="doReenable(app)"
            >
              {{ t("apps.act_reenable") }}
            </n-button>

            <n-button
              v-else
              size="small"
              class="app-btn"
              type="primary"
              :loading="pending[app.kind]"
              @click="askDisable(app)"
            >
              {{ t("apps.act_disable") }}
            </n-button>

            <n-button
              v-if="app.installed && appRouteOf(app.kind)"
              size="small"
              class="app-btn app-btn--quiet"
              @click="openSettings(app.kind)"
            >
              {{ t("apps.act_settings") }}
            </n-button>

            <!-- 没装、只剩一份配置：给的是「清除配置」，不是「卸载」 -->
            <n-button
              v-if="phaseOf(app) === 'residual'"
              size="small"
              class="app-btn app-btn--danger"
              secondary
              type="error"
              @click="askPurge(app)"
            >
              {{ t("apps.act_purge") }}
            </n-button>

            <n-button
              v-if="app.installed"
              size="small"
              class="app-btn app-btn--danger"
              secondary
              type="error"
              @click="askUninstall(app)"
            >
              {{ t("apps.act_uninstall") }}
            </n-button>
          </div>
        </div>
      </n-grid-item>
    </n-grid>

    <ServiceAppsCard />

    <PortOwnerCard />

    <!-- 停用：说清「配置留着」，并把会一起置灰的引用摆出来 -->
    <n-modal
      :show="confirmKind === 'disable'"
      preset="card"
      class="disable-modal"
      :style="{ width: 'min(560px, calc(100vw - 32px))' }"
      :title="t('apps.disable_title', { name: confirmApp?.name ?? '' })"
      :bordered="false"
      @update:show="closeConfirm"
    >
      <div class="impact-body">
        <p class="impact-line">{{ t("apps.disable_body") }}</p>
        <template v-if="impact && impactItems.length">
          <p class="impact-line impact-line--warn">
            {{ t("apps.disable_impact", { n: impactItems.length }) }}
          </p>
          <ul class="impact-list">
            <li v-for="item in impactItems" :key="`${item.source}-${item.id}`">
              <span class="impact-src">{{
                item.source === "static_nat4"
                  ? t("apps.src_static_nat")
                  : item.source === "flow"
                    ? "FLOW"
                    : t("apps.src_dst_ip_rule")
              }}</span>
              <span class="impact-label">{{ item.label }}</span>
            </li>
          </ul>
        </template>
        <p v-else-if="impact" class="impact-line impact-line--quiet">
          {{ t("apps.disable_impact_none") }}
        </p>
      </div>
      <template #footer>
        <n-flex justify="end" :size="8">
          <n-button size="small" class="app-btn" @click="closeConfirm">
            {{ t("apps.cancel") }}
          </n-button>
          <n-button
            size="small"
            class="app-btn"
            :loading="!!confirmApp && pending[confirmApp.kind]"
            @click="confirmApp && doDisable(confirmApp)"
          >
            {{ t("apps.disable_ok") }}
          </n-button>
        </n-flex>
      </template>
    </n-modal>

    <!-- 卸载：三段式，最后一段是「不可恢复」 -->
    <n-modal
      :show="confirmKind === 'uninstall'"
      preset="card"
      class="uninstall-modal"
      :style="{ width: 'min(480px, calc(100vw - 32px))' }"
      :title="t('apps.uninstall_title', { name: confirmApp?.name ?? '' })"
      :bordered="false"
      @update:show="closeConfirm"
    >
      <div class="uninstall-body">
        <p class="uninstall-line uninstall-line--warn">
          {{ t("apps.uninstall_will") }}
        </p>
        <p class="uninstall-line">{{ t("apps.uninstall_keep") }}</p>
        <p class="uninstall-line uninstall-line--gone">
          {{ t("apps.uninstall_gone") }}
        </p>
      </div>
      <template #footer>
        <n-flex justify="end" :size="8">
          <n-button size="small" class="app-btn" @click="closeConfirm">
            {{ t("apps.cancel") }}
          </n-button>
          <n-button
            size="small"
            class="app-btn"
            type="error"
            :loading="!!confirmApp && pending[confirmApp.kind]"
            @click="confirmApp && doUninstall(confirmApp)"
          >
            {{ t("apps.uninstall_ok") }}
          </n-button>
        </n-flex>
      </template>
    </n-modal>

    <!-- 清除残留配置：说清「没装、只删配置」，不借用卸载的措辞 -->
    <n-modal
      :show="confirmKind === 'purge'"
      preset="card"
      class="uninstall-modal"
      :style="{ width: 'min(480px, calc(100vw - 32px))' }"
      :title="t('apps.purge_title', { name: confirmApp?.name ?? '' })"
      :bordered="false"
      @update:show="closeConfirm"
    >
      <div class="uninstall-body">
        <p class="uninstall-line uninstall-line--warn">
          {{ t("apps.purge_will") }}
        </p>
        <p class="uninstall-line uninstall-line--gone">
          {{ t("apps.purge_keep") }}
        </p>
      </div>
      <template #footer>
        <n-flex justify="end" :size="8">
          <n-button size="small" class="app-btn" @click="closeConfirm">
            {{ t("apps.cancel") }}
          </n-button>
          <n-button
            size="small"
            class="app-btn"
            type="error"
            :loading="!!confirmApp && pending[confirmApp.kind]"
            @click="confirmApp && doPurge(confirmApp)"
          >
            {{ t("apps.purge_ok") }}
          </n-button>
        </n-flex>
      </template>
    </n-modal>

    <AppDrawer v-model:show="open" :kind="current" @saved="reload" />
  </n-flex>
</template>

<style scoped>
.apps-page {
  flex: 1;
}
.app-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1;
  padding: 16px 18px;
  border: 1px solid var(--m3-outline-divider);
  border-radius: 14px;
  background: var(--m3-surface);
}
.app-head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}
.app-avatar {
  width: 34px;
  height: 34px;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: 50%;
  background: var(--m3-primary-container);
  color: var(--m3-primary);
  font-size: 14px;
  font-weight: 600;
}
.app-title {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.app-title strong {
  font-size: 15px;
  font-weight: 600;
  line-height: 1.3;
  color: var(--m3-on-surface);
}
.app-title span {
  color: var(--m3-on-surface-variant);
  font-size: 11.5px;
  line-height: 1.3;
}
.app-spacer {
  flex: 1;
}
.app-description {
  margin: 0;
  color: var(--m3-on-surface-variant);
  font-size: 12.5px;
  line-height: 1.6;
}
/* 状态容器：颜色只说明状态，不加描边、不做小圆点 */
.app-state-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 22px;
  padding: 0 9px;
  border-radius: 6px;
  font-size: 11px;
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  background: var(--m3-surface-container);
  color: var(--m3-on-surface-variant);
}
.app-state-chip.is-running {
  background: color-mix(
    in srgb,
    var(--m3-success, #2f9e44) 14%,
    var(--m3-surface)
  );
  color: color-mix(in srgb, var(--m3-success, #2f9e44) 74%, #000);
}
.app-state-chip.is-enabled {
  background: color-mix(in srgb, #b26a00 14%, var(--m3-surface));
  color: #7a4a00;
}
.app-state-chip.is-stopped {
  background: var(--m3-surface-highest);
}
.app-state-chip.is-absent {
  background: var(--m3-surface-container);
  color: var(--m3-on-surface-variant);
}
/* 只剩一份配置：底色与「未安装」同族，加一圈细边表示「有个壳留着」 */
.app-state-chip.is-residual {
  background: var(--m3-surface-container);
  color: var(--m3-on-surface-variant);
  box-shadow: inset 0 0 0 1px var(--m3-outline-variant);
}
.app-meta {
  display: flex;
  align-items: baseline;
  gap: 6px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--m3-on-surface-variant);
}
.app-meta b {
  font-weight: 500;
  color: var(--m3-on-surface-variant);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* 资源与接线是事实行：键固定宽，值可换行，窄屏不把整行挤出卡片 */
.app-facts {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 12px;
  border-top: 1px solid var(--m3-outline-divider);
}
.app-fact {
  display: flex;
  align-items: baseline;
  gap: 8px;
  font-size: 12px;
  line-height: 1.5;
}
.app-fact-key {
  flex: none;
  width: 28px;
  color: var(--m3-on-surface-variant);
}
.app-fact-val {
  min-width: 0;
  color: var(--m3-on-surface);
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}
/* 只有真缺陷才染告警色：对全网监听、出口网卡不在、载波断 */
.app-fact--warn .app-fact-key,
.app-fact--warn .app-fact-val {
  color: var(--hig-warning);
}
.app-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.app-chip {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border-radius: 6px;
  background: var(--m3-surface-container);
  color: var(--m3-on-surface-variant);
  font-size: 10.5px;
  line-height: 1;
  white-space: nowrap;
}
.app-foot {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 2px;
}
.app-btn {
  height: 32px;
  border-radius: 8px;
  font-size: 12px;
}
/* 停用是收缩动作，不用主色抢眼；卸载/清配置用描边危险按钮，与同排按钮同 32 高 */
.app-btn--quiet {
  --n-border: 1px solid var(--m3-outline-variant);
  color: var(--m3-on-surface-variant);
}
.app-btn--danger {
  margin-left: auto;
}
.uninstall-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.uninstall-line {
  margin: 0;
  line-height: 1.6;
  color: var(--m3-on-surface-variant);
}
.uninstall-line--warn {
  color: var(--m3-on-surface);
}
.uninstall-line--gone {
  color: var(--m3-error, #b3261e);
}
/* 停用确认里的「会一起动到谁」：清单只列名字，不抢按钮的注意力 */
.impact-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.impact-line {
  margin: 0;
  line-height: 1.6;
  color: var(--m3-on-surface-variant);
}
.impact-line--warn {
  color: var(--m3-on-surface);
}
.impact-line--quiet {
  opacity: 0.75;
}
.impact-list {
  margin: 0;
  padding: 10px 12px;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 6px;
  border-radius: 12px;
  background: var(--m3-surface-container-high, rgba(127, 127, 127, 0.08));
  max-height: 220px;
  overflow: auto;
}
.impact-list li {
  display: flex;
  align-items: baseline;
  gap: 8px;
  font-size: 13px;
  line-height: 1.5;
}
.impact-src {
  flex: none;
  font-size: 11px;
  letter-spacing: 0.02em;
  opacity: 0.7;
}
.impact-label {
  color: var(--m3-on-surface);
  word-break: break-all;
}
@media (max-width: 700px) {
  .app-card {
    padding: 16px;
  }
}
</style>
