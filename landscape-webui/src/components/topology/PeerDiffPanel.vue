<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";

import type { LldpDiffLink, LldpVanishedLink } from "@/api/systemLldp";
import { useLldpStore } from "@/stores/lldpNeighbors";

const { t } = useI18n();
const store = useLldpStore();

const open = ref(false);
const action_error = ref("");

const counts = computed(() => store.diff_counts);
const loaded = computed(() => store.diff !== null);

function peer_name(link: LldpDiffLink): string {
  return link.system_name ?? link.chassis_id;
}

function busy(key: string): boolean {
  return store.claiming === key;
}

async function claim(link: LldpDiffLink): Promise<void> {
  action_error.value = "";
  try {
    await store.CLAIM_LINK(link);
  } catch (err: unknown) {
    action_error.value = error_text(err);
  }
}

async function unclaim(id: string): Promise<void> {
  action_error.value = "";
  try {
    await store.UNCLAIM_LINK(id);
  } catch (err: unknown) {
    action_error.value = error_text(err);
  }
}

function error_text(err: unknown): string {
  if (typeof err === "object" && err !== null && "response" in err) {
    const data = (err as { response?: { data?: { message?: unknown } } })
      .response?.data;
    if (typeof data?.message === "string" && data.message !== "") {
      return data.message;
    }
  }
  return err instanceof Error ? err.message : String(err);
}

function vanished_text(item: LldpVanishedLink): string {
  return item.reason === "iface_absent"
    ? t("topology.diff.reason_iface_absent")
    : t("topology.diff.reason_not_heard");
}
</script>

<template>
  <section class="pdiff" data-testid="peer-diff">
    <header class="pdiff__bar">
      <button
        type="button"
        class="pdiff__toggle"
        :aria-expanded="open"
        data-testid="peer-diff-toggle"
        @click="open = !open"
      >
        <span class="pdiff__chevron" :class="{ 'pdiff__chevron--open': open }"
          >›</span
        >
        <span>{{ t("topology.diff.title") }}</span>
        <span
          class="pdiff__badge"
          :class="{ 'pdiff__badge--idle': store.pending_count === 0 }"
          >{{ store.pending_count }}</span
        >
      </button>
      <span class="pdiff__summary">
        {{
          t("topology.diff.summary", {
            fresh: counts.new_links,
            confirmed: counts.confirmed,
            gone: counts.vanished,
          })
        }}
      </span>
    </header>

    <div v-if="open" class="pdiff__body">
      <p v-if="!loaded" class="pdiff__hint">
        {{
          store.diff_pending === "failed"
            ? t("topology.diff.load_failed")
            : t("topology.diff.loading")
        }}
      </p>

      <template v-else>
        <div class="pdiff__group" data-testid="peer-diff-new">
          <div class="pdiff__ghead">
            <strong>{{ t("topology.diff.group_new") }}</strong>
            <span>{{ counts.new_links }}</span>
          </div>
          <p v-if="counts.new_links === 0" class="pdiff__hint">
            {{ t("topology.diff.group_new_empty") }}
          </p>
          <ul v-else class="pdiff__list">
            <li
              v-for="link in store.diff?.new_links ?? []"
              :key="`n-${link.iface}-${link.chassis_id}-${link.port_id}`"
            >
              <div class="pdiff__line">
                <span class="pdiff__iface">{{ link.iface }}</span>
                <span class="pdiff__arrow">→</span>
                <span class="pdiff__peer" :title="peer_name(link)">{{
                  peer_name(link)
                }}</span>
                <span class="pdiff__port">{{ link.port_id }}</span>
              </div>
              <button
                type="button"
                class="pdiff__act"
                :disabled="
                  busy(`${link.iface}|${link.chassis_id}|${link.port_id}`)
                "
                data-testid="peer-diff-claim"
                @click="claim(link)"
              >
                {{ t("topology.diff.action_claim") }}
              </button>
            </li>
          </ul>
        </div>

        <div class="pdiff__group" data-testid="peer-diff-confirmed">
          <div class="pdiff__ghead">
            <strong>{{ t("topology.diff.group_confirmed") }}</strong>
            <span>{{ counts.confirmed }}</span>
          </div>
          <p v-if="counts.confirmed === 0" class="pdiff__hint">
            {{ t("topology.diff.group_confirmed_empty") }}
          </p>
          <ul v-else class="pdiff__list">
            <li
              v-for="link in store.diff?.confirmed_links ?? []"
              :key="`c-${link.claim_id ?? link.iface}`"
            >
              <div class="pdiff__line">
                <span class="pdiff__iface">{{ link.iface }}</span>
                <span class="pdiff__arrow">→</span>
                <span class="pdiff__peer" :title="peer_name(link)">{{
                  peer_name(link)
                }}</span>
                <span class="pdiff__port">{{ link.port_id }}</span>
                <span v-if="link.note" class="pdiff__note">{{
                  link.note
                }}</span>
              </div>
              <button
                type="button"
                class="pdiff__act pdiff__act--quiet"
                :disabled="busy(link.claim_id ?? '')"
                data-testid="peer-diff-unclaim"
                @click="link.claim_id && unclaim(link.claim_id)"
              >
                {{ t("topology.diff.action_unclaim") }}
              </button>
            </li>
          </ul>
        </div>

        <div class="pdiff__group" data-testid="peer-diff-vanished">
          <div class="pdiff__ghead">
            <strong>{{ t("topology.diff.group_vanished") }}</strong>
            <span>{{ counts.vanished }}</span>
          </div>
          <p v-if="counts.vanished === 0" class="pdiff__hint">
            {{ t("topology.diff.group_vanished_empty") }}
          </p>
          <ul v-else class="pdiff__list">
            <li
              v-for="item in store.diff?.vanished_links ?? []"
              :key="`v-${item.claim.id}`"
            >
              <div class="pdiff__line">
                <span class="pdiff__iface">{{ item.claim.iface }}</span>
                <span class="pdiff__arrow">→</span>
                <span class="pdiff__peer" :title="item.claim.chassis_id">{{
                  item.claim.system_name ?? item.claim.chassis_id
                }}</span>
                <span class="pdiff__port">{{ item.claim.port_id }}</span>
                <span class="pdiff__note">{{ vanished_text(item) }}</span>
              </div>
              <button
                type="button"
                class="pdiff__act pdiff__act--quiet"
                :disabled="busy(item.claim.id)"
                data-testid="peer-diff-unclaim"
                @click="unclaim(item.claim.id)"
              >
                {{ t("topology.diff.action_unclaim") }}
              </button>
            </li>
          </ul>
        </div>
      </template>

      <p v-if="action_error" class="pdiff__err">{{ action_error }}</p>
      <p class="pdiff__foot">{{ t("topology.diff.footnote") }}</p>
    </div>
  </section>
</template>

<style scoped>
.pdiff {
  border-top: 1px solid var(--hig-separator);
  margin-top: 10px;
  padding-top: 10px;
  min-width: 0;
}

.pdiff__bar {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.pdiff__toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex: none;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: 6px;
  background: transparent;
  color: var(--hig-text1);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.pdiff__toggle:hover {
  background: var(--hig-fill-secondary, transparent);
}

.pdiff__chevron {
  display: inline-block;
  transform: rotate(0deg);
  transition: transform 120ms ease;
  color: var(--hig-text3);
}

.pdiff__chevron--open {
  transform: rotate(90deg);
}

.pdiff__badge {
  min-width: 18px;
  height: 18px;
  padding: 0 5px;
  border-radius: 9px;
  background: var(--hig-warn-container, var(--hig-fill-secondary, transparent));
  color: var(--hig-text1);
  font-size: 11px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 18px;
  text-align: center;
}

.pdiff__badge--idle {
  background: var(--hig-fill-secondary, transparent);
  color: var(--hig-text3);
}

.pdiff__summary {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pdiff__body {
  padding: 10px 0 0;
}

.pdiff__group + .pdiff__group {
  margin-top: 12px;
}

.pdiff__ghead {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding-bottom: 6px;
}

.pdiff__ghead strong {
  color: var(--hig-text2);
  font-size: 12px;
  font-weight: 600;
}

.pdiff__ghead span {
  color: var(--hig-text3);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.pdiff__list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.pdiff__list li {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 40px;
  padding: 0 0 0 0;
  border-bottom: 1px solid var(--hig-separator);
}

.pdiff__list li:last-child {
  border-bottom: none;
}

.pdiff__line {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  flex: 1 1 auto;
  color: var(--hig-text2);
  font-size: 12px;
  white-space: nowrap;
  overflow: hidden;
}

.pdiff__iface {
  color: var(--hig-text1);
  font-weight: 500;
}

.pdiff__arrow {
  color: var(--hig-text3);
}

.pdiff__peer {
  overflow: hidden;
  text-overflow: ellipsis;
}

.pdiff__port {
  color: var(--hig-text3);
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
}

.pdiff__note {
  color: var(--hig-text3);
  font-size: 11px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.pdiff__act {
  flex: none;
  height: 26px;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: 6px;
  background: transparent;
  color: var(--hig-text1);
  font-size: 12px;
  cursor: pointer;
}

.pdiff__act:hover:not(:disabled) {
  background: var(--hig-fill-secondary, transparent);
}

.pdiff__act:disabled {
  color: var(--hig-text3);
  cursor: default;
}

.pdiff__act--quiet {
  color: var(--hig-text2);
}

.pdiff__hint {
  margin: 0;
  padding: 4px 0;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 18px;
}

.pdiff__err {
  margin: 8px 0 0;
  color: var(--hig-warn, var(--hig-text2));
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}

.pdiff__foot {
  margin: 10px 0 0;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}

@media (max-width: 760px) {
  .pdiff__bar {
    flex-wrap: wrap;
    gap: 6px;
  }

  .pdiff__summary {
    white-space: normal;
  }

  .pdiff__list li {
    align-items: flex-start;
    padding: 8px 0;
    gap: 8px;
  }

  .pdiff__line {
    flex-wrap: wrap;
    white-space: normal;
    gap: 4px 6px;
  }

  .pdiff__peer,
  .pdiff__port,
  .pdiff__note {
    overflow: visible;
    white-space: normal;
    overflow-wrap: anywhere;
  }
}
</style>
