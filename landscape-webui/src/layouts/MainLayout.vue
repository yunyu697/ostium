<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch, computed } from "vue";
import { useRouter, useRoute } from "vue-router";
import RouteTabs from "@/components/layout/header/RouteTabs.vue";
import ObjTabBar from "@/components/layout/ObjTabBar.vue";
import GlobalTopNav from "@/components/layout/GlobalTopNav.vue";

import { useI18n } from "vue-i18n";
import { Menu } from "@vicons/carbon";
import AppIcon from "@/components/icons/AppIcon.vue";
import { LANDSCAPE_TOKEN_KEY } from "@/lib/common";
import { useFrontEndStore } from "@/stores/front_end_config";
import { useCapabilityStore } from "@/stores/capability";
import { usePtyStore } from "@/stores/pty";
import { useEnrolledDeviceStore } from "@/stores/enrolled_device";
import IntervalFetch from "@/components/layout/header/IntervalFetch.vue";
import GlobalTerminal from "@/components/GlobalTerminal.vue";
import OstiumSiderBar from "@/layouts/OstiumSiderBar.vue";
import ThemeMenu from "@/components/layout/header/ThemeMenu.vue";
import UpdateBadge from "@/components/layout/header/UpdateBadge.vue";
import SafeModeBanner from "@/components/layout/SafeModeBanner.vue";
import { useSafeModeStore } from "@/stores/safe_mode";

import { useMobileLayout } from "@/composables/useMobileLayout";

const mobile = useMobileLayout();
const menuOpen = ref(false);
watch(mobile, () => {
  menuOpen.value = false;
});

const router = useRouter();
const route = useRoute();
const { t } = useI18n();

// T8 系统页（404 / 不可用）在稿侧就不挂左侧对象树：这两页没有可导航的对象，
// 侧栏把四十多个入口摆出来只是噪音，所以按路由 meta 收起侧栏与页头，页面自带出口。
const bare = computed(() => Boolean(route.meta?.bare));

const frontEndStore = useFrontEndStore();
const capabilityStore = useCapabilityStore();
const ptyStore = usePtyStore();
const enrolledDeviceStore = useEnrolledDeviceStore();
const safeModeStore = useSafeModeStore();

onMounted(() => safeModeStore.START_POLLING());
onUnmounted(() => safeModeStore.STOP_POLLING());

void capabilityStore.LOAD();

watch(
  () => route.path,
  () => {
    menuOpen.value = false;
    void enrolledDeviceStore.UPDATE_INFO();
  },
  { immediate: true },
);

function logout() {
  localStorage.removeItem(LANDSCAPE_TOKEN_KEY);
  frontEndStore.INSERT_USERNAME("");
  router.push("/login");
}

// Anchor jumps alone do not move focus when the target is a layout wrapper, so
// make the target programmatically focusable and focus it explicitly.
function focusRegion(id: string) {
  const el = document.getElementById(id);
  if (!el) return;
  if (!el.hasAttribute("tabindex")) el.setAttribute("tabindex", "-1");
  el.focus({ preventScroll: false });
}
</script>

<template>
  <div style="flex: 1">
    <a
      class="skip-link"
      href="#main-content"
      @click.prevent="focusRegion('main-content')"
      >{{ t("common.skip_to_content") }}</a
    >
    <a
      class="skip-link"
      href="#primary-navigation"
      @click.prevent="focusRegion('primary-navigation')"
      >{{ t("common.skip_to_nav") }}</a
    >
    <n-layout v-if="!bare" position="absolute" has-sider>
      <OstiumSiderBar :mobile="mobile" v-model:open="menuOpen" />
      <n-layout>
        <n-layout-header class="app-header" bordered>
          <n-flex
            style="flex: 1; width: 0"
            justify="space-between"
            align="center"
            :wrap="false"
          >
            <n-button
              v-if="mobile"
              quaternary
              circle
              :aria-label="t('common.navigation')"
              :aria-expanded="menuOpen"
              @click="menuOpen = true"
            >
              <template #icon><n-icon :component="Menu" /></template>
            </n-button>
            <RouteTabs v-if="!mobile" />
            <GlobalTopNav v-if="!mobile" />
            <div
              v-if="!mobile"
              id="page-topbar-extra"
              class="page-topbar-extra"
            ></div>

            <n-flex :size="[4, 0]" class="header-actions">
              <ThemeMenu />
              <PresentationMode></PresentationMode>
              <UpdateBadge />
              <n-flex align="center">
                <n-button
                  quaternary
                  circle
                  class="header-action"
                  :class="{ 'is-on': ptyStore.isOpen }"
                  :aria-label="'WebShell'"
                  :title="'WebShell'"
                  @click="ptyStore.toggleOpen"
                >
                  <template #icon>
                    <AppIcon role="terminal" :size="18" />
                  </template>
                </n-button>
              </n-flex>
              <span class="header-sep" aria-hidden="true"></span>
              <n-flex align="center">
                <n-button
                  quaternary
                  circle
                  class="header-action is-danger"
                  @click="logout"
                  :aria-label="t('common.logout')"
                  :title="t('common.logout')"
                >
                  <template #icon>
                    <AppIcon role="logout" :size="18" />
                  </template>
                </n-button>
              </n-flex>
              <IntervalFetch :mobile="mobile" />
            </n-flex>
          </n-flex>
        </n-layout-header>

        <SafeModeBanner />

        <div
          class="workspace"
          :class="{
            'dock-bottom': ptyStore.dockPosition === 'bottom',
            'has-safe-banner': safeModeStore.active,
          }"
        >
          <GlobalTerminal />
          <n-layout
            :native-scrollbar="false"
            class="layout-content"
            content-style="flex:1; display: flex; flex-direction: column; height: 100%; min-height: 0;"
            content-class="main-body"
            id="main-content"
            tabindex="-1"
          >
            <ObjTabBar />
            <div class="main-view">
              <RouterView :key="route.name" />
            </div>
          </n-layout>
        </div>
      </n-layout>
    </n-layout>
    <!-- T8 系统页：整页只有居中卡，没有侧栏与页头 -->
    <div v-else class="bare-shell">
      <RouterView :key="route.name" />
    </div>
  </div>
</template>

<style scoped>
.bare-shell {
  display: flex;
  min-height: 100vh;
  background: var(--v0-bg);
}
.app-header .header-actions {
  flex: 0 0 auto;
}
.page-topbar-extra {
  display: flex;
  align-items: center;
  gap: 16px;
  min-width: 0;
  flex: 0 0 auto;
}
.page-topbar-extra:empty {
  display: none;
}
.header-sep {
  width: 1px;
  height: 16px;
  margin: 0 2px;
  background: var(--hig-separator);
}
.header-action.is-danger:hover {
  color: var(--hig-err);
}
.app-header {
  height: 56px;
  padding: 0 var(--m3-header-inset) 0 0;
  display: flex;
  background: var(--m3-surface);
}
.workspace {
  position: absolute;
  inset: var(--v0-topbar-h, 56px) 0 0 0;
  display: flex;
  flex-direction: row-reverse;
  gap: 8px;
}
.workspace.dock-bottom {
  flex-direction: column-reverse;
}
.workspace.has-safe-banner {
  inset: calc(var(--v0-topbar-h, 56px) + var(--safe-banner-height, 56px)) 0 0 0;
}
.layout-content {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  padding: 0 var(--m3-header-inset, 16px);
}
.main-view {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
}
@media (max-width: 768px) {
  .app-header {
    height: 56px;
    padding: 0 8px;
  }
  .workspace {
    inset: var(--v0-topbar-h, 56px) 0 0 0;
  }
  .workspace.has-safe-banner {
    inset: calc(var(--v0-topbar-h, 56px) + var(--safe-banner-height, 88px)) 0 0
      0;
  }
  .layout-content {
    padding: 0 16px;
  }
}

/* Skip links stay off-screen until focused. When focused they dock to the top
   centre — clear of the rail brand on the left and the header actions on the
   right — so the first Tab of the page offers a way past the 40-odd rail
   items without covering either. */
.skip-link {
  position: absolute;
  left: -9999px;
  top: 0;
  z-index: 4000;
  padding: 10px 16px;
  border-radius: 10px;
  background: var(--m3-surface);
  color: var(--m3-on-surface);
  font-size: 13px;
  font-weight: 550;
  text-decoration: none;
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.18);
}

.skip-link:focus,
.skip-link:focus-visible {
  position: fixed;
  left: 50%;
  transform: translateX(-50%);
  top: 12px;
  outline: 2px solid var(--m3-primary);
  outline-offset: 2px;
}
</style>
