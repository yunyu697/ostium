<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { get_port_owners, type PortCheckItem } from "@/api/sys";

const { t } = useI18n();
const items = ref<PortCheckItem[]>([]);
const loading = ref(false);
const error = ref("");

async function load() {
  loading.value = true;
  error.value = "";
  try {
    const data = await get_port_owners();
    items.value = data.items ?? [];
  } catch (e: any) {
    const msg =
      e?.response?.data?.message ??
      e?.response?.data ??
      e?.message ??
      String(e);
    error.value = typeof msg === "string" ? msg : t("apps.ports_probe_failed");
  } finally {
    loading.value = false;
  }
}

const stateLabel = (s: PortCheckItem["state"]) =>
  s === "free"
    ? t("apps.ports_free")
    : s === "conflict"
      ? t("apps.ports_conflict")
      : t("apps.ports_used");

/** 一行里只放得下一次监听；同进程的 tcp/udp 合并，title 给完整值。 */
function bindText(item: PortCheckItem) {
  if (!item.binds.length) return "—";
  const groups = new Map<string, { label: string; addrs: string[] }>();
  for (const b of item.binds) {
    const proc = b.process ?? "?";
    const key = `${proc}|${b.pid ?? ""}`;
    const label = `${proc}${b.pid ? ` (${b.pid})` : ""}`;
    const g = groups.get(key) ?? { label, addrs: [] };
    g.addrs.push(`${b.proto} ${b.addr}`);
    groups.set(key, g);
  }
  return [...groups.values()]
    .map((g) => `${g.label} · ${g.addrs.join(", ")}`)
    .join("; ");
}

onMounted(load);
</script>

<template>
  <section class="ov-card port-card">
    <div class="ov-card-h">
      <span class="t">{{ t("apps.ports_title") }}</span>
      <span class="n">{{ t("apps.ports_subtitle") }}</span>
      <span class="sp" />
      <n-button size="small" :loading="loading" @click="load">
        {{ t("apps.ports_refresh") }}
      </n-button>
    </div>
    <div class="ov-card-b">
      <p v-if="error" class="port-error">{{ error }}</p>
      <table v-else class="ov-tbl port-tbl">
        <thead>
          <tr>
            <th class="col-port">{{ t("apps.ports_port") }}</th>
            <th class="col-use">{{ t("apps.ports_reserved") }}</th>
            <th class="col-state">{{ t("apps.ports_state") }}</th>
            <th>{{ t("apps.ports_process") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in items" :key="item.port">
            <td class="col-port port-num">{{ item.port }}</td>
            <td class="col-use">{{ item.reserved ?? "—" }}</td>
            <td class="col-state">
              <span class="port-chip" :class="`is-${item.state}`">{{
                stateLabel(item.state)
              }}</span>
            </td>
            <td class="port-bind" :title="bindText(item)">
              <span>{{ bindText(item) }}</span>
              <span
                v-if="item.state === 'conflict' && item.expected"
                class="port-want"
              >
                {{ t("apps.ports_expected", { name: item.expected }) }}
              </span>
            </td>
          </tr>
          <tr v-if="!items.length && !loading">
            <td colspan="4" class="port-empty">{{ t("apps.ports_empty") }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>

<style scoped>
.port-card {
  min-width: 0;
}
.port-tbl {
  table-layout: fixed;
}
.col-port {
  width: 76px;
}
.col-use {
  width: 180px;
}
.col-state {
  width: 92px;
}
.port-num {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.port-chip {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border-radius: 8px;
  font-size: 11px;
  line-height: 16px;
  background: var(--hig-subtle);
  color: var(--hig-text3);
}
.port-chip.is-used {
  background: color-mix(in srgb, var(--hig-ok) 18%, transparent);
  color: var(--hig-ok);
}
.port-chip.is-conflict {
  background: color-mix(in srgb, var(--hig-err) 18%, transparent);
  color: var(--hig-err);
}
.port-bind {
  overflow: hidden;
  text-overflow: ellipsis;
}
.port-bind span {
  overflow: hidden;
  text-overflow: ellipsis;
}
.port-want {
  margin-left: 8px;
  color: var(--hig-err);
  font-size: 12px;
}
.port-error {
  margin: 8px 0 0;
  color: var(--hig-err);
  font-size: 13px;
  line-height: 20px;
}
.port-empty {
  color: var(--hig-text3);
  text-align: center;
}
@media (max-width: 900px) {
  .col-port {
    width: 64px;
  }
  .col-use {
    width: 140px;
  }
  .col-state {
    width: 84px;
  }
}
@media (max-width: 640px) {
  .port-tbl {
    table-layout: auto;
  }
  .col-use {
    width: auto;
  }
}
</style>
