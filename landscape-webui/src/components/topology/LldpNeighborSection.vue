<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { LldpNeighbor } from "@/api/systemLldp";
import { useLldpStore } from "@/stores/lldpNeighbors";

const { t } = useI18n();
const store = useLldpStore();

const empty_text = computed(() => {
  switch (store.empty_reason) {
    case "unsupported":
      return t("topology.lldp.empty_unsupported");
    case "not_listening":
      return t("topology.lldp.empty_not_listening");
    case "silent":
      return t("topology.lldp.empty_silent");
    default:
      return t("topology.lldp.loading");
  }
});

const note = computed(() => {
  const listening = store.listening_names;
  return listening.length > 0
    ? t("topology.lldp.note_listening", { ifaces: listening.join(" · ") })
    : t("topology.lldp.note");
});

const failed_text = computed(() =>
  store.failed_ifaces
    .map(
      (i) => `${i.name}：${i.last_error ?? t("topology.lldp.error_unknown")}`,
    )
    .join(" · "),
);

/** 对端名字优先用系统名，没有就退回机箱 ID——两者都没有是不可能的（解析阶段就要求有）。 */
function peer_name(n: LldpNeighbor): string {
  return n.system_name ?? n.chassis_id;
}

function peer_meta(n: LldpNeighbor): string {
  return n.system_desc ?? n.chassis_id;
}

function port_label(n: LldpNeighbor): string {
  return n.port_desc ?? n.port_id;
}

/** 剩余有效期按秒向上取整；已过期的不展示（后端快照里本就不会返回）。 */
function remaining(expires_at: number): string {
  const secs = expires_at - Math.floor(Date.now() / 1000);
  if (secs <= 0) return t("topology.lldp.expired");
  if (secs < 60) return t("topology.lldp.remaining_secs", { secs });
  return t("topology.lldp.remaining_mins", { mins: Math.ceil(secs / 60) });
}
</script>

<template>
  <section class="pg-card lldp" data-testid="lldp-neighbors">
    <header class="lldp__head">
      <div class="lldp__titles">
        <strong>{{ t("topology.lldp.title") }}</strong>
        <span class="lldp__note">{{ note }}</span>
      </div>
      <span class="lldp__count">
        {{ t("topology.lldp.count", { n: store.neighbors.length }) }}
      </span>
    </header>

    <p v-if="store.neighbors.length === 0" class="lldp__empty">
      {{ empty_text }}
    </p>

    <template v-else>
      <table class="lldp__tbl">
        <thead>
          <tr>
            <th>{{ t("topology.lldp.col_iface") }}</th>
            <th>{{ t("topology.lldp.col_peer") }}</th>
            <th>{{ t("topology.lldp.col_port") }}</th>
            <th>{{ t("topology.lldp.col_mgmt") }}</th>
            <th>{{ t("topology.lldp.col_ttl") }}</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="n in store.neighbors"
            :key="`${n.iface}|${n.chassis_id}|${n.port_id}`"
          >
            <td>
              <span class="lldp__iface">{{ n.iface }}</span>
            </td>
            <td>
              <span class="lldp__peer">{{ peer_name(n) }}</span>
              <span class="lldp__sub" :title="peer_meta(n)">{{
                peer_meta(n)
              }}</span>
            </td>
            <td>
              <span class="lldp__port">{{ port_label(n) }}</span>
              <span
                v-if="n.port_desc && n.port_desc !== n.port_id"
                class="lldp__sub"
              >
                {{ n.port_id }}
              </span>
            </td>
            <td class="lldp__mono">{{ n.mgmt_addr ?? "—" }}</td>
            <td class="lldp__mono">{{ remaining(n.expires_at) }}</td>
          </tr>
        </tbody>
      </table>
    </template>

    <p v-if="failed_text" class="lldp__err">{{ failed_text }}</p>
  </section>
</template>

<style scoped>
.lldp {
  min-width: 0;
}

.lldp__head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  padding: 0 0 10px;
  border-bottom: 1px solid var(--hig-separator);
  min-width: 0;
}

.lldp__titles {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  flex-wrap: wrap;
}

.lldp__titles strong {
  color: var(--hig-text1);
  font-size: 13px;
  font-weight: 600;
}

.lldp__note {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}

.lldp__count {
  margin-left: auto;
  flex: none;
  color: var(--hig-text3);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.lldp__empty {
  margin: 0;
  padding: 16px 0 4px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
  text-align: center;
}

.lldp__tbl {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}

.lldp__tbl th {
  height: 36px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 11px;
  font-weight: 600;
  text-align: left;
}

.lldp__tbl td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text2);
  font-size: 12px;
  vertical-align: middle;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.lldp__tbl tr:last-child td {
  border-bottom: none;
}

.lldp__tbl th:nth-child(1),
.lldp__tbl td:nth-child(1) {
  width: 18%;
}

.lldp__tbl th:nth-child(2),
.lldp__tbl td:nth-child(2) {
  width: 30%;
}

.lldp__tbl th:nth-child(3),
.lldp__tbl td:nth-child(3) {
  width: 22%;
}

.lldp__tbl th:nth-child(4),
.lldp__tbl td:nth-child(4) {
  width: 18%;
}

.lldp__tbl th:nth-child(5),
.lldp__tbl td:nth-child(5) {
  width: 12%;
}

.lldp__iface,
.lldp__peer,
.lldp__port {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.lldp__peer {
  color: var(--hig-text1);
  font-weight: 500;
}

.lldp__sub {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 14px;
}

.lldp__mono {
  font-variant-numeric: tabular-nums;
}

.lldp__err {
  margin: 8px 0 0;
  color: var(--hig-warn, var(--hig-text2));
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}

@media (max-width: 760px) {
  .lldp__tbl thead {
    display: none;
  }

  .lldp__tbl,
  .lldp__tbl tbody,
  .lldp__tbl tr,
  .lldp__tbl td {
    display: block;
    width: 100%;
  }

  .lldp__tbl tr {
    padding: 10px 0;
    border-bottom: 1px solid var(--hig-separator);
  }

  .lldp__tbl tr:last-child {
    border-bottom: none;
  }

  .lldp__tbl td {
    height: auto;
    padding: 2px 0;
    border-bottom: none;
    white-space: normal;
  }

  .lldp__tbl td:nth-child(1),
  .lldp__tbl td:nth-child(5) {
    width: auto;
  }
}
</style>
