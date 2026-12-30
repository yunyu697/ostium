<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { AppSummary } from "@/api/apps";
import type { AppWiring } from "@/api/wiring";
import { wiringHealthy } from "@/lib/overview";
import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";

const props = withDefaults(
  defineProps<{
    wirings: AppWiring[];
    apps: AppSummary[];
    panelRunning: boolean;
    panelPort?: number;
  }>(),
  { wirings: () => [], apps: () => [], panelRunning: false, panelPort: 443 },
);

const { t } = useI18n({ useScope: "global" });

const rows = computed(() => {
  const panel = {
    key: "panel",
    name: t("sysinfo.overview.panel"),
    iface: "web",
    address: `:${props.panelPort}`,
    status: props.panelRunning
      ? t("sysinfo.overview.healthy")
      : t("sysinfo.overview.unavailable"),
    tone: props.panelRunning ? "mint" : "coral",
    to: "/about",
  };
  const apps = props.apps.map((app) => {
    const wiring = props.wirings.find((w) => w.app_id === app.kind);
    const healthy = wiringHealthy(wiring?.health_json);
    let status = t("sysinfo.overview.healthy");
    let tone = "mint";
    if (!wiring) {
      status = t("sysinfo.overview.not_wired");
      tone = "gray";
    } else if (!healthy) {
      status = app.running
        ? t("sysinfo.overview.partial")
        : t("sysinfo.overview.unavailable");
      tone = app.running ? "amber" : "coral";
    } else if (!app.enabled) {
      status = t("sysinfo.overview.not_enabled");
      tone = "gray";
    }
    return {
      key: app.kind,
      name: app.name,
      iface: wiring?.iface_name || t("sysinfo.overview.no_iface"),
      address: wiring
        ? `${wiring.subnet || "--"} · :${wiring.mixed_port ?? "--"}`
        : "--",
      status,
      tone,
      to: `/apps/${app.kind}`,
    };
  });
  return [panel, ...apps];
});

/** 概览默认只展开异常项，正常项折在表尾，避免半栏被正常行撑满。 */
const expanded = ref(false);
const issueRows = computed(() =>
  rows.value.filter((row) => row.tone === "amber" || row.tone === "coral"),
);
const okRows = computed(() =>
  rows.value.filter((row) => row.tone !== "amber" && row.tone !== "coral"),
);
const visibleRows = computed(() =>
  expanded.value ? rows.value : issueRows.value,
);
</script>

<template>
  <div class="ov-svc">
    <div class="ov-svc-scroll">
      <table class="ov-tbl">
        <thead>
          <tr>
            <th>{{ t("sysinfo.overview.service") }}</th>
            <th>{{ t("sysinfo.overview.iface") }}</th>
            <th>{{ t("sysinfo.overview.address") }}</th>
            <th>{{ t("sysinfo.overview.status") }}</th>
            <th class="is-end">{{ t("sysinfo.overview.action") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in visibleRows" :key="row.key">
            <td>
              <span class="ov-svc-name">
                <span class="ov-dot" :class="`is-${row.tone}`"></span>
                {{ row.name }}
              </span>
            </td>
            <td class="mono">{{ row.iface }}</td>
            <td class="mono">{{ row.address }}</td>
            <td>
              <span class="ov-chip" :data-tone="row.tone">{{
                row.status
              }}</span>
            </td>
            <td class="is-end">
              <router-link class="ov-link" :to="row.to">
                {{ t("sysinfo.overview.detail") }}
              </router-link>
            </td>
          </tr>
          <tr v-if="!rows.length">
            <td colspan="5" class="ov-empty">
              {{ t("sysinfo.overview.no_wiring") }}
              <router-link class="ov-link" :to="{ name: 'routes.wiring' }">
                {{ t("sysinfo.overview.no_wiring_open") }}
              </router-link>
            </td>
          </tr>
          <tr v-else-if="!visibleRows.length">
            <td colspan="5" class="ov-empty">
              <span class="ov-dot is-mint"></span>
              {{ t("sysinfo.overview.all_healthy", { n: rows.length }) }}
              <router-link class="ov-link" :to="{ name: 'routes.wiring' }">
                {{ t("sysinfo.overview.no_wiring_open") }}
              </router-link>
            </td>
          </tr>
          <tr v-if="okRows.length" class="ov-svc-more">
            <td colspan="5">
              <button
                type="button"
                class="ov-link ov-svc-toggle"
                :aria-expanded="expanded"
                @click="expanded = !expanded"
              >
                {{
                  expanded
                    ? t("sysinfo.overview.hide_normal")
                    : t("sysinfo.overview.show_normal", { n: okRows.length })
                }}
              </button>
            </td>
          </tr>
        </tbody>
      </table>
      <!-- 390 下五列表格会把地址压成 198.19.0.；改成卡片，地址整行可换行。 -->
      <div class="ov-svc-cards">
        <router-link
          v-for="row in visibleRows"
          :key="row.key"
          class="ov-svc-card"
          :to="row.to"
        >
          <span class="ov-svc-card__top">
            <span class="ov-svc-name">
              <span class="ov-dot" :class="`is-${row.tone}`"></span>
              {{ row.name }}
            </span>
            <span class="ov-chip" :data-tone="row.tone">{{ row.status }}</span>
          </span>
          <span class="ov-svc-card__meta">
            <span class="mono">{{ row.iface }}</span>
            <span class="mono">{{ row.address }}</span>
          </span>
          <span class="ov-link">{{ t("sysinfo.overview.detail") }}</span>
        </router-link>
        <OverviewEmpty
          v-if="!rows.length"
          :title="t('sysinfo.overview.no_wiring')"
          :hint="t('sysinfo.overview.no_wiring_hint')"
          to="/wiring"
          :label="t('sysinfo.overview.no_wiring_open')"
        />
        <div v-else-if="!visibleRows.length" class="ov-empty">
          <span class="ov-dot is-mint"></span>
          {{ t("sysinfo.overview.all_healthy", { n: rows.length }) }}
          <router-link class="ov-link" :to="{ name: 'routes.wiring' }">
            {{ t("sysinfo.overview.no_wiring_open") }}
          </router-link>
        </div>
        <button
          v-if="okRows.length"
          type="button"
          class="ov-link ov-svc-toggle"
          :aria-expanded="expanded"
          @click="expanded = !expanded"
        >
          {{
            expanded
              ? t("sysinfo.overview.hide_normal")
              : t("sysinfo.overview.show_normal", { n: okRows.length })
          }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.ov-svc-cards {
  display: none;
}
.ov-svc-card {
  display: grid;
  gap: 6px;
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  background: var(--hig-surface);
  color: var(--hig-text2);
  text-decoration: none;
}
.ov-svc-card__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.ov-svc-card__meta {
  display: grid;
  gap: 2px;
  min-width: 0;
  color: var(--hig-text2);
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}
.ov-svc-card .ov-link {
  justify-self: end;
  font-size: 12px;
  font-weight: 600;
}
@media (max-width: 600px) {
  .ov-svc-scroll {
    display: none;
  }
  .ov-svc-cards {
    display: grid;
    gap: 8px;
  }
}
</style>
