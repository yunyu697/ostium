<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

import type { Peer } from "@/lib/network/lldp_peers";
import { peer_label } from "@/lib/network/lldp_peers";

/**
 * 对端详情：只读。LLDP 说了什么、本机这个口手工归谁，两栏摆在一起看，
 * 谁也不改写谁——冲突只解释，不修正。
 */
const props = defineProps<{
  peer: Peer;
  now: number;
  peers_on_iface: number;
}>();

const { t } = useI18n();

const name = computed(() => peer_label(props.peer));
const peer_count_note = computed(() => {
  const ifaces = new Set(props.peer.links.map((link) => link.iface));
  return t("topology.peer.conflict_multi_iface_note", { n: ifaces.size });
});
const multi_peer_note = computed(() =>
  t("topology.peer.conflict_multi_peer_note", { n: props.peers_on_iface }),
);

function attach_label(link: Peer["links"][number]): string {
  if (link.local.controller !== null && link.local.controller !== "") {
    return t("topology.peer.attach_bridge", { name: link.local.controller });
  }
  return t("topology.peer.attach_standalone");
}

function remaining(expires_at: number): string {
  const secs = Math.max(expires_at - props.now, 0);
  if (secs < 120) {
    return t("topology.lldp.remaining_secs", { secs });
  }
  return t("topology.lldp.remaining_mins", { mins: Math.floor(secs / 60) });
}
</script>

<template>
  <section class="pg-card peer-detail" data-testid="topology-peer-detail">
    <div class="peer-detail__head">
      <strong>{{ name }}</strong>
      <span class="peer-detail__badge">{{
        t("topology.peer.source_badge")
      }}</span>
      <span class="peer-detail__type">{{ t("topology.peer.title") }}</span>
      <span class="pg-sp" />
      <span class="peer-detail__note">{{
        t("topology.peer.detail_note")
      }}</span>
    </div>

    <dl class="peer-detail__facts">
      <div>
        <dt>{{ t("topology.peer.field_chassis") }}</dt>
        <dd>{{ props.peer.chassis_id }} · {{ props.peer.chassis_kind }}</dd>
      </div>
      <div>
        <dt>{{ t("topology.peer.field_mgmt") }}</dt>
        <dd>{{ props.peer.mgmt_addr ?? "—" }}</dd>
      </div>
      <div>
        <dt>{{ t("topology.peer.field_desc") }}</dt>
        <dd>{{ props.peer.system_desc ?? "—" }}</dd>
      </div>
    </dl>

    <table class="peer-detail__tbl">
      <thead>
        <tr>
          <th>{{ t("topology.peer.col_iface") }}</th>
          <th>{{ t("topology.peer.col_attach") }}</th>
          <th>{{ t("topology.peer.col_port") }}</th>
          <th>{{ t("topology.peer.col_remain") }}</th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="link in props.peer.links"
          :key="`${link.iface}|${link.port_id}`"
        >
          <td :data-label="t('topology.peer.col_iface')">
            <span class="peer-detail__iface">{{ link.iface }}</span>
            <span class="peer-detail__state">{{
              link.local.up
                ? t("topology.peer.link_up")
                : t("topology.peer.link_down")
            }}</span>
          </td>
          <td :data-label="t('topology.peer.col_attach')">
            <span class="peer-detail__val">{{ attach_label(link) }}</span>
          </td>
          <td :data-label="t('topology.peer.col_port')">
            <span class="peer-detail__val">{{
              link.port_desc ?? link.port_id
            }}</span>
          </td>
          <td :data-label="t('topology.peer.col_remain')">
            <span class="peer-detail__val">{{
              remaining(link.expires_at)
            }}</span>
          </td>
        </tr>
      </tbody>
    </table>

    <ul v-if="props.peer.conflicts.length > 0" class="peer-detail__conf">
      <li v-if="props.peer.conflicts.includes('iface_multi_peer')">
        <span class="peer-detail__tag">{{
          t("topology.peer.conflict_multi_peer")
        }}</span>
        {{ multi_peer_note }}
      </li>
      <li v-if="props.peer.conflicts.includes('peer_multi_iface')">
        <span class="peer-detail__tag">{{
          t("topology.peer.conflict_multi_iface")
        }}</span>
        {{ peer_count_note }}
      </li>
      <li v-if="props.peer.conflicts.includes('peer_on_wan')">
        <span class="peer-detail__tag">{{ t("topology.peer.upstream") }}</span>
        {{ t("topology.peer.upstream_note") }}
      </li>
    </ul>
  </section>
</template>

<style scoped>
.peer-detail {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px 16px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-card);
  background: var(--hig-card);
}

.peer-detail__head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  font-size: 15px;
}

.peer-detail__head strong {
  overflow: hidden;
  color: var(--hig-text);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.peer-detail__badge {
  flex: none;
  padding: 0 6px;
  height: 18px;
  border: 1px solid color-mix(in srgb, var(--hig-accent) 42%, transparent);
  border-radius: var(--hig-r-4);
  color: var(--hig-accent);
  font-size: 10px;
  font-weight: 700;
  line-height: 16px;
  letter-spacing: 0.04em;
}

.peer-detail__type {
  flex: none;
  color: var(--hig-text2);
  font-size: 12px;
}

.peer-detail__note {
  flex: none;
  color: var(--hig-text3);
  font-size: 11.5px;
}

/* 卡头是单行排布，窄档放不下「标题 + 来源徽标 + 类型 + 只读说明」，只读说明必须换行，
   否则它会把整张卡撑出视口（390 档实测溢出 43px，右侧被硬切）。 */
@media (max-width: 640px) {
  .peer-detail__head {
    flex-wrap: wrap;
    row-gap: 4px;
  }

  .peer-detail__head .pg-sp {
    display: none;
  }

  .peer-detail__note {
    flex: 1 1 100%;
    min-width: 0;
    white-space: normal;
  }
}

.peer-detail__facts {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 28px;
  margin: 0;
  font-size: 12px;
}

.peer-detail__facts div {
  display: flex;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
}

.peer-detail__facts dt {
  color: var(--hig-text3);
}

.peer-detail__facts dd {
  margin: 0;
  color: var(--hig-text);
  word-break: break-all;
}

.peer-detail__tbl {
  width: 100%;
  border-collapse: collapse;
  font-size: 12.5px;
}

.peer-detail__tbl th {
  height: 36px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text3);
  font-size: 11.5px;
  font-weight: 500;
  text-align: left;
  white-space: nowrap;
}

.peer-detail__tbl td {
  height: 40px;
  padding: 0 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text);
}

.peer-detail__iface {
  font-weight: 600;
}

.peer-detail__state {
  margin-left: 6px;
  color: var(--hig-text3);
  font-size: 11px;
}

/* 长端口描述与桥名一律单行省略：窄档也不许把表格撑破 */
.peer-detail__val {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.peer-detail__conf {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0;
  padding: 0;
  list-style: none;
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
}

.peer-detail__tag {
  margin-right: 6px;
  padding: 0 6px;
  border-radius: var(--hig-r-4);
  color: var(--hig-warn);
  background: color-mix(in srgb, var(--hig-warn) 12%, transparent);
  font-size: 10.5px;
  font-weight: 600;
}

/* 窄档：表格逐行改块式，字段名在值上方，不出现只剩一串值的行 */
@media (max-width: 760px) {
  .peer-detail__tbl thead {
    display: none;
  }

  .peer-detail__tbl tr {
    display: block;
    padding: 10px 0;
    border-bottom: 1px solid var(--hig-separator);
  }

  .peer-detail__tbl td {
    display: flex;
    align-items: baseline;
    gap: 8px;
    height: auto;
    padding: 2px 0;
    border: none;
  }

  .peer-detail__tbl td[data-label]::before {
    content: attr(data-label);
    flex: none;
    width: 84px;
    color: var(--hig-text3);
    font-size: 11.5px;
  }

  .peer-detail__val {
    min-width: 0;
  }
}
</style>
