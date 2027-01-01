<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import { get_all_wan_links } from "@/api/services/wan_link";
import { activeObjectTab, type ObjectTabDef } from "@/router/object_tabs";

const route = useRoute();
const router = useRouter();
const { t } = useI18n();

const active = computed(() => activeObjectTab(route.name));
const group = computed(() => active.value?.group ?? null);

/** `/links` 管理页没有 :id；点「概览 / 设置」时用第一条链路补 id，取不到就禁用这两枚。 */
const firstLinkId = ref<string | null>(null);
let linkReq: Promise<void> | null = null;

function currentLinkId(): string | null {
  const id = route.params.id;
  if (typeof id === "string" && id) return id;
  return firstLinkId.value;
}

function ensureFirstLinkId() {
  if (group.value?.key !== "WAN") return;
  if (currentLinkId() || linkReq) return;
  linkReq = get_all_wan_links()
    .then((list) => {
      const first = Array.isArray(list)
        ? list.find((item) => item?.id !== undefined && item?.id !== null)
        : null;
      if (first) firstLinkId.value = String(first.id);
    })
    .catch(() => undefined)
    .finally(() => {
      linkReq = null;
    });
}

watch(
  () => [group.value?.key, route.params.id],
  () => {
    void ensureFirstLinkId();
  },
  { immediate: true },
);

function targetOf(tab: ObjectTabDef) {
  if (tab.paramTargetName && typeof route.params.id === "string") {
    return { name: tab.paramTargetName, params: { id: route.params.id } };
  }
  if (tab.needsLinkId) {
    const id = currentLinkId();
    return id ? { name: tab.targetName, params: { id } } : null;
  }
  return { name: tab.targetName };
}

function isDisabled(tab: ObjectTabDef): boolean {
  const target = targetOf(tab);
  if (!target) return true;
  return !router.hasRoute(target.name);
}

function go(tab: ObjectTabDef) {
  if (active.value?.tab.key === tab.key) return;
  const target = targetOf(tab);
  if (!target || !router.hasRoute(target.name)) return;
  void router.push(target);
}
</script>

<template>
  <div
    v-if="group"
    class="objtabbar"
    role="tablist"
    :aria-label="t('routes.objtab_aria')"
  >
    <button
      v-for="tab in group.tabs"
      :key="tab.key"
      type="button"
      role="tab"
      class="chip"
      :class="{ on: active?.tab.key === tab.key }"
      :aria-selected="active?.tab.key === tab.key"
      :disabled="isDisabled(tab)"
      @click="go(tab)"
    >
      {{ t(tab.labelKey) }}
    </button>
    <span class="objtabbar__sp" aria-hidden="true"></span>
    <span v-if="group.objectHint" class="objtabbar__hint">
      {{ t("routes.objtab_hint") }}
    </span>
  </div>
</template>
