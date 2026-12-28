<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

/**
 * T8 系统页的错误两页（404 / 不可用）共用一块 620 白卡：
 * 大号数字（404 / 状态码）→ 标题 → 一句说明 → 一个主动作 → 可选的四码表 → 页脚版本与时间。
 * 稿 `screens.html#f-t8` 的「错误 620」；不带左侧对象树，由布局层按 `meta.bare` 收起。
 */
const { t } = useI18n();

withDefaults(
  defineProps<{
    /** 大号数字位；不可用页没有状态码，可留空 */
    code?: string;
    title: string;
    desc?: string;
    /** 404 才带「常见四码」表 */
    showCodes?: boolean;
  }>(),
  { showCodes: false },
);

const version = __APP_VERSION__;

const stamp = computed(() => {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
});

const codes = ["401", "403", "502", "500"] as const;
</script>

<template>
  <div class="sp-page">
    <div class="sp-card">
      <div v-if="code" class="sp-code">{{ code }}</div>
      <h1 class="sp-t">{{ title }}</h1>
      <p v-if="desc" class="sp-d">{{ desc }}</p>
      <div class="sp-act">
        <slot />
      </div>

      <div v-if="showCodes" class="sp-codes">
        <div class="sp-sec">{{ t("not_found.codes_title") }}</div>
        <div class="sp-grid">
          <div v-for="c in codes" :key="c" class="sp-cell">
            <b>{{ t(`not_found.c${c}_t`) }}</b>
            <span>{{ t(`not_found.c${c}_d`) }}</span>
          </div>
        </div>
      </div>

      <div class="sp-foot">v{{ version }} · {{ stamp }}</div>
    </div>
  </div>
</template>

<style scoped>
.sp-page {
  flex: 1;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  min-height: 100%;
  padding: 40px;
  background: var(--v0-bg);
  overflow: auto;
}

.sp-card {
  width: 620px;
  max-width: 100%;
  padding: 30px;
  border: 1px solid var(--v0-line);
  border-radius: 18px;
  background: var(--v0-panel);
  box-shadow: 0 8px 30px rgba(22, 27, 35, 0.06);
}

.sp-code {
  margin: 0;
  font-size: 44px;
  line-height: 1.1;
  font-weight: 700;
  letter-spacing: -0.03em;
  color: var(--v0-txt);
}

.sp-t {
  margin: 6px 0 0;
  font-size: 17px;
  line-height: 1.4;
  font-weight: 650;
  color: var(--v0-txt);
}

.sp-d {
  margin: 8px 0 0;
  font-size: var(--v0-fs-body, 12.5px);
  line-height: 1.7;
  color: var(--v0-mut);
  max-width: 560px;
}

.sp-act {
  display: flex;
  gap: 10px;
  margin-top: 18px;
}

.sp-codes {
  margin-top: 24px;
  padding-top: 16px;
  border-top: 1px solid var(--v0-line2);
}

.sp-sec {
  font-size: var(--v0-fs-aux, 12px);
  font-weight: 600;
  color: var(--v0-mut);
}

.sp-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
  margin-top: 8px;
}

.sp-cell {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 4px;
  min-height: 62px;
  padding: 12px;
  border-radius: var(--v0-r-cell, 10px);
  background: #f7f9fc;
}

.sp-cell b {
  font-size: var(--v0-fs-body, 12.5px);
  font-weight: 600;
  color: var(--v0-txt);
}

.sp-cell span {
  font-size: 11px;
  line-height: 1.6;
  min-height: 36px;
  color: var(--v0-mut);
}

.sp-foot {
  margin-top: 18px;
  padding-top: 14px;
  border-top: 1px solid var(--v0-line2);
  font-family: var(--v0-font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 11px;
  color: var(--v0-faint);
}

.sp-act :deep(.n-button) {
  height: 40px;
  padding: 0 16px;
  font-size: var(--v0-fs-btn, 13px);
  border-radius: var(--v0-r-btn, 10px);
}
</style>
