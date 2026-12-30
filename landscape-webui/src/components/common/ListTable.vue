<script setup lang="ts">
import { computed, getCurrentInstance } from "vue";
import { useI18n } from "vue-i18n";
import type { ListColumn } from "./listTable";
import OverviewEmpty from "@/components/overview/OverviewEmpty.vue";

/**
 * T2 清单页共用行表。
 *
 * 为什么不用 n-data-table / ResponsiveDataTable：行高、表头高、选中条都由组件内部
 * 决定，皮肤压不进去（Flow 页与设备页都是因此换成手写行的）。这里把那张表抽成
 * 一个薄壳：列定义给顺序与宽度，单元格全交给 slot，行高只留三档。
 *
 * 四档行高（CONTROLS.md C-19 与端口表 C-16）：
 *   obj     118  对象有身份（应用 / 设备 / 隧道）—— 两行文字 + 一句用途
 *   row100  100  字段型宽表（端口转发 / NAT 映射）—— 每行一组短字段，行间要有呼吸
 *   line     56  纯条目（规则 / 路由 / 账号）
 *   compact  40  密集行（库版本 / 日志）
 */
const props = withDefaults(
  defineProps<{
    cols: ListColumn[];
    // 行对象形状由页面决定，壳层不做类型约束（否则每页都要在模板里 as 一遍）。
    rows: any[];
    density?: "obj" | "row100" | "line" | "compact";
    /** 当前选中对象的 key；为 null 时无选中行。 */
    selected?: string | null;
    /** 返回该行的 key；缺省读 row.id，再缺省用索引。 */
    rowKey?: (row: any, i: number) => string;
    /** 空态三段式：标题 / 说明 / 动作（动作可以是路径或点击）。 */
    emptyTitle?: string;
    emptyHint?: string;
    emptyLabel?: string;
    emptyTo?: string;
    /** 动作是页内点击时置 true，并监听 @empty-action。 */
    emptyClickable?: boolean;
    loading?: boolean;
  }>(),
  {
    density: "line",
    selected: null,
    rowKey: undefined,
    emptyTitle: "",
    emptyHint: "",
    emptyLabel: "",
    emptyTo: "",
    emptyClickable: false,
    loading: false,
  },
);

const emit = defineEmits<{
  (e: "select", key: string): void;
  (e: "empty-action"): void;
}>();
const { t } = useI18n({ useScope: "global" });
const inst = getCurrentInstance();

/* 只读表（没有页面接 @select）不该可点：点了没反应的行按缺陷算。
 * 判据不能读 `useAttrs()`：`@select` 已在 `defineEmits` 里声明，Vue 3 会把已声明
 * 事件的监听器从 attrs 里摘掉，于是 attrs 永远拿不到 onSelect、整表恒为 is-static
 * （2026-12-28 N27 实测：点 /net-settings 的行完全没反应，段头仍停在默认对象）。
 * 改读 vnode.props —— 它是模板原始传入的监听器，不受 emits 声明影响。 */
const clickable = computed(() => {
  const p = (inst?.vnode.props || {}) as Record<string, unknown>;
  return typeof p.onSelect === "function";
});

/* 列轨道由 cols 决定：表头与每行共用同一份 --list-cols，宽度才不会错行。 */
const colsStyle = computed(() =>
  props.cols.map((c) => c.w || "minmax(0, 1fr)").join(" "),
);

function keyOf(row: any, i: number): string {
  if (props.rowKey) return props.rowKey(row, i);
  const r = row as { id?: unknown; key?: unknown };
  if (r?.key != null) return String(r.key);
  if (r?.id != null) return String(r.id);
  return String(i);
}
</script>

<template>
  <div
    class="list-table"
    :class="[`is-${density}`, { 'is-static': !clickable }]"
    :style="{ '--list-cols': colsStyle }"
  >
    <div class="list-head" role="row">
      <span
        v-for="c in cols"
        :key="c.key"
        class="list-h"
        :class="{ 'is-right': c.align === 'right' }"
        role="columnheader"
        >{{ c.label }}</span
      >
    </div>

    <div v-if="loading" class="list-loading">
      <n-spin :show="true" :description="t('common.loading')" />
    </div>

    <OverviewEmpty
      v-else-if="rows.length === 0"
      :title="emptyTitle"
      :hint="emptyHint"
      :label="emptyLabel"
      :to="emptyTo || undefined"
      :clickable="emptyClickable"
      class="list-empty"
      @action="emit('empty-action')"
    />

    <div v-else class="list-body" role="rowgroup">
      <div
        v-for="(row, i) in rows"
        :key="keyOf(row, i)"
        class="list-row"
        :class="{ 'is-sel': selected !== null && selected === keyOf(row, i) }"
        role="row"
        :tabindex="clickable ? 0 : undefined"
        @click="clickable && emit('select', keyOf(row, i))"
        @keydown.enter="clickable && emit('select', keyOf(row, i))"
      >
        <div
          v-for="c in cols"
          :key="c.key"
          class="list-cell"
          :class="{ 'is-right': c.align === 'right' }"
        >
          <slot :name="`cell-${c.key}`" :row="row" :index="i" />
        </div>
      </div>
    </div>
  </div>
</template>
