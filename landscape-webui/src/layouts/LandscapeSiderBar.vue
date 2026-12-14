<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import { useMediaQuery } from "@vueuse/core";
import CopyRight from "@/components/CopyRight.vue";
import AppIcon from "@/components/icons/AppIcon.vue";
import AppMark from "@/components/apps/AppMark.vue";
import LandscapeMark from "@/components/brand/LandscapeMark.vue";
import { useAppsCatalog } from "@/stores/apps_catalog";
import { useCapabilityStore } from "@/stores/capability";
import {
  APP_ROUTE,
  navigation,
  type NavigationItem,
} from "@/router/navigation";

const props = defineProps<{ mobile: boolean }>();
const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const capabilityStore = useCapabilityStore();
const appsCatalog = useAppsCatalog();
const open = defineModel<boolean>("open", { default: false });
// 2026-12-14 产品拍板：900–1199 用 96px 图标轨，1200 以上才展开 248px。
// 移动抽屉始终完整展开，关掉就滑出屏幕。
const wide = useMediaQuery("(min-width: 1200px)");
const expanded = computed(() => props.mobile || wide.value);

/**
 * 侧栏结构是静态的七组（对齐原型 NAV）；「应用」组里再拼一份动态子项：
 * 已启用的应用直接出现在组里（顺序与应用管理页卡片一致），
 * 详情从「应用管理 → 卡片 → 详情」的三跳压成侧栏一跳。
 */
const nav = computed<NavigationItem[]>(() =>
  navigation.map((group) => {
    if (group.name !== "routes.group_apps") return group;
    const apps: NavigationItem[] = appsCatalog.enabledKinds.flatMap((kind) => {
      const name = APP_ROUTE[kind];
      return name ? [{ name, appKind: kind as NavigationItem["appKind"] }] : [];
    });
    return { ...group, children: [...(group.children ?? []), ...apps] };
  }),
);

onMounted(() => {
  // 失败时 store 留空，组里只剩「应用管理」，不挡其它导航
  void appsCatalog.LOAD();
});

function isAvailable(item: NavigationItem): boolean {
  // 占位入口不绑路由，router.resolve 会拿不到 meta，直接放行让它在侧栏可见
  if (item.disabled) return true;
  if (item.children) return item.children.some((c) => isAvailable(c));
  const capability = router.resolve({ name: item.name }).meta.capability;
  return typeof capability !== "string" || capabilityStore.HAS(capability);
}

const railGroups = computed(() =>
  nav.value
    .filter((item) => isAvailable(item))
    .map((item) => ({
      ...item,
      children: item.children?.filter((c) => isAvailable(c)),
    }))
    // 能力过滤后子项可能全空：有 children 字段但被清空的组不再渲染，
    // 否则会留下一个点了没有对应路由的空组头。
    .filter((item) => item.children === undefined || item.children.length > 0),
);

const activeMenu = computed(() => String(route.meta.activeMenu ?? route.name));

function isGroupActive(group: NavigationItem) {
  if (group.name === activeMenu.value) return true;
  return !!group.children?.some((c) => c.name === activeMenu.value);
}

function openRoute(name: string) {
  open.value = false;
  router.push({ name });
}

function handleGroup(group: NavigationItem) {
  // 只有没有 children 的叶子入口会走到这里；有 children 的组头统一走
  // toggleGroup，组头永远不导航，避免误把「展开/收起」当跳转。
  openRoute(group.name);
}

/**
 * 分组可折叠，对齐设计稿的 .grph + .grpbody 两层结构：
 * 组头只做层级（chevron + 13/600），导航是组里的项。
 * 默认全展开，避免进来就看不到入口；点组头才收起，点项才是导航。
 */
const collapsed = ref<Record<string, boolean>>({});
function isOpen(name: string) {
  return !collapsed.value[name];
}
function toggleGroup(group: NavigationItem) {
  // 图标轨没有展开态可读的组内列表：点组头直接进第一项，
  // 其余子项由 hover / focus 的浮层承接，避免点了只剩一个空壳。
  if (!expanded.value) {
    const first = group.children?.find((c) => !c.disabled);
    if (first) openRoute(first.name);
    return;
  }
  collapsed.value = {
    ...collapsed.value,
    [group.name]: !collapsed.value[group.name],
  };
}
/**
 * 原型 renderNav 每次 hashchange 都重建整份 nav，展开态一律回 1。
 * 这里照同一套手感：换页后所有分组恢复展开，不留上一页的折叠残留。
 */
watch(
  () => route.fullPath,
  () => {
    collapsed.value = {};
  },
);
</script>

<template>
  <div
    v-if="mobile"
    class="rail-scrim"
    :class="{ show: open }"
    aria-hidden="true"
    @click="open = false"
  />

  <nav
    class="m3-rail"
    id="primary-navigation"
    tabindex="-1"
    :class="{
      'is-expanded': expanded,
      'is-compact': !expanded,
      'is-mobile': mobile,
      'is-open': mobile && open,
    }"
    :inert="mobile && !open"
    :aria-label="t('common.main_nav')"
  >
    <div class="rail-head">
      <div class="rail-logo" aria-hidden="true"><LandscapeMark /></div>
      <div class="rail-brand">
        <strong>Ostium</strong>
        <span>Router Console</span>
      </div>
      <button
        v-if="mobile"
        class="rail-toggle"
        :aria-label="t('common.close_nav')"
        :title="t('common.close_nav')"
        @click="open = false"
      >
        <AppIcon role="chevron-left" :size="14" />
      </button>
    </div>

    <div class="rail-scroll">
      <div
        v-for="(group, idx) in railGroups"
        :key="group.name"
        class="rail-group"
        :class="{
          'is-active': isGroupActive(group),
          'rail-section': !!group.children?.length,
        }"
      >
        <!-- 工具页（系统设置 / 关于）不是任何分组的子项；画一条分隔线把它
             和数据与平台分开，避免看起来像最后一个分组的子项。只在第一
             条游离入口前画，后面两条工具页保持连排。 -->
        <div
          v-if="
            idx > 0 &&
            !group.children?.length &&
            railGroups[idx - 1]?.children?.length
          "
          class="rail-rule"
          aria-hidden="true"
        />
        <button
          v-if="group.children?.length"
          class="rail-item rail-parent rail-head-btn"
          :class="{ 'is-open': isOpen(group.name) }"
          :aria-expanded="isOpen(group.name)"
          :aria-label="t(group.name)"
          :title="t(group.name)"
          @click="toggleGroup(group)"
        >
          <AppIcon
            v-if="!expanded"
            :role="
              group.iconRole ||
              group.children.find((c) => c.iconRole)?.iconRole ||
              'dashboard'
            "
            :size="16"
          />
          <span class="rail-caret">
            <AppIcon role="chevron-right" :size="11" />
          </span>
          <span class="rail-label">{{ t(group.name) }}</span>
        </button>
        <button
          v-else
          class="rail-item rail-parent"
          :class="{ on: isGroupActive(group) }"
          :aria-label="t(group.name)"
          :title="t(group.name)"
          @click="handleGroup(group)"
        >
          <AppIcon v-if="group.iconRole" :role="group.iconRole" :size="16" />
          <span class="rail-label">{{ t(group.name) }}</span>
        </button>

        <div
          v-if="group.children?.length && (isOpen(group.name) || !expanded)"
          class="rail-children"
        >
          <button
            v-for="child in group.children"
            :key="child.name"
            class="rail-child"
            :class="{
              on:
                !child.disabled &&
                String(route.meta.activeMenu ?? route.name) === child.name,
              'is-soon': child.disabled,
            }"
            :disabled="child.disabled"
            :aria-current="
              !child.disabled &&
              String(route.meta.activeMenu ?? route.name) === child.name
                ? 'page'
                : undefined
            "
            @click="!child.disabled && openRoute(child.name)"
          >
            <span v-if="child.appKind" class="rail-app-mark">
              <AppMark :kind="child.appKind" />
            </span>
            <AppIcon
              v-else-if="child.iconRole"
              :role="child.iconRole"
              :size="16"
            />
            <span v-else class="rail-child__dot" />
            <span>{{ t(child.name) }}</span>
          </button>
        </div>
      </div>
    </div>

    <div class="rail-foot">
      <CopyRight v-if="mobile" :icon="true" />
      <template v-else>Ostium</template>
    </div>
  </nav>
</template>
