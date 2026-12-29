<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import { copy_with_fallback } from "@/lib/common";
import { read_places, rel_stamp, type RecentPlace } from "@/lib/recent_places";

/**
 * T8 系统页的错误两页（404 / 不可用）共用一块 620 白卡。
 * 稿 `screens.html#f-t8`「错误 620」的顺序是：
 *   404 数字 → 标题 → 一句说明 → 两枚动作（回总览 / 搜对象）→ 常见四码 → trace 行 → 最近访问四行。
 * 不带左侧对象树，由布局层按 `meta.bare` 收起。
 *
 * 两处与帧不同，理由写这里（LANDING §6.40 同一条）：
 *   1) 帧的 trace 行写「可在「关于 / 诊断」里查这条」，但关于页没有按 trace 反查的接口，
 *      照抄就是做不到的承诺；改成「点这串可复制」，让这串真能被带走（族内规则⑤只读值都能复制）。
 *   2) 帧的「最近访问」是四条写死示例；这里读 `lib/recent_places` 的本地记录（这台浏览器真看过哪几页），
 *      没有记录时不立空段，改一句指路（族内规则④空态要指路，不写「暂无」）。
 */
const { t, te } = useI18n();
const router = useRouter();

const props = withDefaults(
  defineProps<{
    /** 大号数字位；不可用页没有状态码，可留空 */
    code?: string;
    title: string;
    desc?: string;
    /** 404 才带「常见四码」表、「最近访问」段与「搜对象」 */
    showCodes?: boolean;
  }>(),
  { showCodes: false },
);

const version = __APP_VERSION__;

const stamp = computed(() => {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
});

const codes = ["401", "403", "502", "500"] as const;

/************ trace ************/

/** 同一会话一个标识：刷新不变，跨页带走时能对上；存 sessionStorage，关标签页即换 */
function trace_id(): string {
  const KEY = "ostium.page_trace";
  try {
    const old = sessionStorage.getItem(KEY);
    if (old) return old;
    const id = Math.random().toString(16).slice(2, 8);
    sessionStorage.setItem(KEY, id);
    return id;
  } catch {
    return Math.random().toString(16).slice(2, 8);
  }
}

const trace_line = computed(() => `trace ${trace_id()} · ${stamp.value}`);

async function copy_trace() {
  const ok = await copy_with_fallback(trace_line.value);
  if (ok) (window as any).$message?.success(t("not_found.trace_copy_ok"));
  else (window as any).$message?.error(t("not_found.trace_copy_fail"));
}

/************ 最近访问 ************/

const recent = computed<RecentPlace[]>(() =>
  props.showCodes ? read_places(4) : [],
);

function recent_time(p: RecentPlace): string {
  const s = rel_stamp(p.at);
  return t(`not_found.r_${s.kind}`, { t: s.text });
}

function go(path: string) {
  router.push(path);
}

/************ 搜对象 ************/

/**
 * 候选不是手写清单，而是路由表里「对象页 / 系统页」本身（`routes.*`、无参数、非错误页）。
 * 手写一份清单必然与路由表漂移；取活的：加了页就自动进搜索，删了页就自动消失。
 * 排序取「路径层级浅的先」（清单页 `/links` `/apps` 在指标页 `/metric/...` 之前），
 * 不是按文案或字母排 —— 按拼音排会把「NAT 与映射」顶到最前，404 里没人想先看这个。
 */
const entries = computed(() => {
  const out: { path: string; label: string }[] = [];
  for (const r of router.getRoutes()) {
    const name = typeof r.name === "string" ? r.name : "";
    if (!name.startsWith("routes.")) continue;
    if (r.path.includes(":")) continue;
    if (r.path === "/unavailable" || r.path === "/about") continue;
    if (!te(name)) continue;
    out.push({ path: r.path, label: t(name) });
  }
  const depth = (p: string) => p.split("/").filter(Boolean).length;
  return out.sort(
    (a, b) => depth(a.path) - depth(b.path) || a.path.localeCompare(b.path),
  );
});

const search_open = ref(false);
const search_q = ref("");

const candidates = computed(() => {
  const q = search_q.value.trim().toLowerCase();
  if (!q) return entries.value.slice(0, 10);
  return entries.value
    .filter(
      (e) =>
        e.label.toLowerCase().includes(q) || e.path.toLowerCase().includes(q),
    )
    .slice(0, 10);
});

function pick(path: string) {
  search_open.value = false;
  search_q.value = "";
  router.push(path);
}
</script>

<template>
  <div class="sp-page">
    <div class="sp-card">
      <div v-if="code" class="sp-code">{{ code }}</div>
      <h1 class="sp-t">{{ title }}</h1>
      <p v-if="desc" class="sp-d">{{ desc }}</p>
      <div class="sp-act">
        <slot />
        <n-popover
          v-if="showCodes"
          v-model:show="search_open"
          trigger="click"
          placement="bottom-start"
          :show-arrow="false"
        >
          <template #trigger>
            <button type="button" class="sp-search-btn">
              {{ t("not_found.act_search") }}
            </button>
          </template>
          <div class="sp-search">
            <n-input
              v-model:value="search_q"
              size="small"
              :placeholder="t('not_found.search_hint')"
            />
            <div class="sp-search-list">
              <div
                v-for="e in candidates"
                :key="e.path"
                class="sp-search-row"
                role="button"
                tabindex="0"
                @click="pick(e.path)"
                @keyup.enter="pick(e.path)"
              >
                <span class="nm">{{ e.label }}</span>
                <span class="pa">{{ e.path }}</span>
              </div>
              <div v-if="!candidates.length" class="sp-search-empty">
                {{ t("not_found.search_empty") }}
              </div>
            </div>
          </div>
        </n-popover>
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

      <div v-if="showCodes" class="sp-trace">
        <span
          class="id"
          role="button"
          tabindex="0"
          @click="copy_trace"
          @keyup.enter="copy_trace"
          >{{ trace_line }}</span
        >
        <span class="hint">{{ t("not_found.trace_hint") }}</span>
      </div>

      <div v-if="showCodes" class="sp-recent">
        <div class="sp-sec">{{ t("not_found.recent_title") }}</div>
        <div v-if="recent.length" class="sp-recent-list">
          <div
            v-for="p in recent"
            :key="p.path"
            class="sp-recent-row"
            role="button"
            tabindex="0"
            @click="go(p.path)"
            @keyup.enter="go(p.path)"
          >
            <span class="nm">{{ t(p.name) }}</span>
            <span class="st">{{ recent_time(p) }}</span>
          </div>
        </div>
        <div v-else class="sp-recent-empty">
          {{ t("not_found.recent_empty") }}
        </div>
      </div>

      <div v-if="!showCodes" class="sp-foot">v{{ version }} · {{ stamp }}</div>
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

/* trace 行：帧 `margin-top:18px; font-size:11px; color:#98a1ad`，可点复制 */
.sp-trace {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 18px;
  font-size: 11px;
  color: var(--v0-faint);
}

.sp-trace .id {
  font-family: var(
    --v0-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    Consolas,
    monospace
  );
  color: var(--v0-mut);
  border-bottom: 1px dashed var(--v0-line2);
  cursor: pointer;
}

.sp-trace .id:hover {
  color: var(--v0-acc);
  border-bottom-color: var(--v0-acc);
}

/* 最近访问：帧 `border-top + margin-top:18px + padding-top:14px`，四行各 34 高、名称 104 宽 */
.sp-recent {
  margin-top: 18px;
  padding-top: 14px;
  border-top: 1px solid var(--v0-line2);
}

.sp-recent-list {
  display: flex;
  flex-direction: column;
  margin-top: 8px;
}

.sp-recent-row {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 34px;
  padding: 0 6px;
  margin: 0 -6px;
  border-radius: 8px;
  cursor: pointer;
}

.sp-recent-row:hover {
  background: #f7f9fc;
}

.sp-recent-row .nm {
  width: 104px;
  font-size: 12px;
  color: var(--v0-strong, #4a545f);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.sp-recent-row .st {
  flex: 1;
  text-align: right;
  font-size: 11px;
  color: var(--v0-faint);
}

.sp-recent-empty {
  margin-top: 8px;
  font-size: 11.5px;
  line-height: 1.7;
  color: var(--v0-faint);
}

.sp-foot {
  margin-top: 18px;
  padding-top: 14px;
  border-top: 1px solid var(--v0-line2);
  font-family: var(
    --v0-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    Consolas,
    monospace
  );
  font-size: 11px;
  color: var(--v0-faint);
}

.sp-act :deep(.n-button) {
  height: 40px;
  padding: 0 16px;
  font-size: var(--v0-fs-btn, 13px);
  border-radius: var(--v0-r-btn, 10px);
}

/* 「搜对象」是第二动作：白底 + 主色描边（帧 `btn lg pd`），不能抢主键 */
.sp-search-btn {
  height: 40px;
  padding: 0 16px;
  font-size: var(--v0-fs-btn, 13px);
  border-radius: var(--v0-r-btn, 10px);
  border: 1px solid var(--v0-acc);
  color: var(--v0-acc);
  background: var(--v0-panel);
  cursor: pointer;
}

.sp-search-btn:hover {
  background: #f2f6ff;
}

.sp-search {
  width: 320px;
}

.sp-search-list {
  margin-top: 8px;
  max-height: 264px;
  overflow-y: auto;
}

.sp-search-row {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 32px;
  padding: 0 8px;
  border-radius: 8px;
  cursor: pointer;
}

.sp-search-row:hover {
  background: #f7f9fc;
}

.sp-search-row .nm {
  flex: 1;
  font-size: 12px;
  color: var(--v0-txt);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.sp-search-row .pa {
  font-family: var(
    --v0-font-mono,
    ui-monospace,
    SFMono-Regular,
    Menlo,
    Consolas,
    monospace
  );
  font-size: 10.5px;
  color: var(--v0-faint);
}

.sp-search-empty {
  padding: 10px 8px;
  font-size: 11.5px;
  color: var(--v0-faint);
}
</style>
