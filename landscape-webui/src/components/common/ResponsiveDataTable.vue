<script lang="ts">
import { computed, defineComponent, h, type PropType } from "vue";
import { useMediaQuery } from "@vueuse/core";
import { NEmpty } from "naive-ui";

/** 把 n-data-table 的 render 结果放回普通模板里：VNode 不能直接进 <component :is>。 */
const CellRender = defineComponent({
  name: "RtCellRender",
  props: {
    render: { type: Function as PropType<(row: any) => any>, default: null },
    row: { type: Object as PropType<any>, required: true },
    field: { type: String, default: "" },
  },
  setup(props) {
    return () => {
      const out = props.render
        ? props.render(props.row)
        : props.row?.[props.field];
      return out === undefined || out === null || out === ""
        ? h("span", { class: "rt-empty" }, "—")
        : out;
    };
  },
});
</script>

<script setup lang="ts">
defineOptions({ name: "ResponsiveDataTable", inheritAttrs: false });

const props = withDefaults(
  defineProps<{
    columns: any[];
    data: any[];
    rowKey?: string | ((row: any) => string | number);
    loading?: boolean;
    mobileBreakpoint?: number;
    /** 手机上第一张卡之前的总数说明，由调用页给已翻译文案。 */
    countLabel?: string;
    emptyDescription?: string;
  }>(),
  {
    rowKey: "id",
    loading: false,
    mobileBreakpoint: 900,
    countLabel: "",
    emptyDescription: "",
  },
);

const isMobile = useMediaQuery(
  computed(() => `(max-width: ${props.mobileBreakpoint}px)`),
);

const actionKeys = new Set([
  "actions",
  "action",
  "ops",
  "operations",
  "operate",
]);

function plainTitle(col: any): string {
  const raw = col?.title ?? col?.key ?? "";
  return typeof raw === "string" ? raw : "";
}

const titleColumn = computed(() => props.columns[0]);
const actionColumn = computed(() => {
  const last = props.columns[props.columns.length - 1];
  const title = plainTitle(last).toLowerCase();
  return last &&
    (actionKeys.has(String(last.key ?? "")) || /操作|action|操作/.test(title))
    ? last
    : null;
});
const fieldColumns = computed(() =>
  props.columns.filter(
    (c) => c !== titleColumn.value && c !== actionColumn.value,
  ),
);

function keyOf(row: any, index: number): string | number {
  if (typeof props.rowKey === "function") return props.rowKey(row);
  return row?.[props.rowKey] ?? row?.key ?? index;
}

function rowKeyFn(row: any, index: number): string | number {
  return keyOf(row, index);
}
</script>

<template>
  <div class="rt-wrap">
    <template v-if="isMobile">
      <div v-if="countLabel" class="rt-count">{{ countLabel }}</div>
      <div v-if="data.length" class="rt-cards">
        <article v-for="(row, i) in data" :key="keyOf(row, i)" class="rt-card">
          <header class="rt-card-head">
            <CellRender
              :render="titleColumn?.render"
              :row="row"
              :field="String(titleColumn?.key ?? '')"
            />
          </header>
          <dl v-if="fieldColumns.length" class="rt-card-fields">
            <div
              v-for="col in fieldColumns"
              :key="String(col.key ?? plainTitle(col))"
              class="rt-field"
            >
              <dt>{{ plainTitle(col) }}</dt>
              <dd>
                <CellRender
                  :render="col.render"
                  :row="row"
                  :field="String(col.key ?? '')"
                />
              </dd>
            </div>
          </dl>
          <footer v-if="actionColumn" class="rt-card-actions">
            <CellRender
              :render="actionColumn.render"
              :row="row"
              :field="String(actionColumn.key ?? '')"
            />
          </footer>
        </article>
      </div>
      <slot v-else name="empty">
        <n-empty class="rt-empty-state" :description="emptyDescription" />
      </slot>
    </template>
    <n-data-table
      v-else
      v-bind="$attrs"
      :columns="columns"
      :data="data"
      :row-key="rowKeyFn"
      :loading="loading"
    >
      <template v-for="(_, name) in $slots" #[name]="slotProps">
        <slot :name="name" v-bind="slotProps || {}" />
      </template>
    </n-data-table>
  </div>
</template>

<style scoped>
.rt-wrap {
  min-width: 0;
}
.rt-count {
  padding: 0 0 8px;
  color: var(--hig-text3);
  font-size: 12px;
  line-height: 16px;
}
.rt-cards {
  display: grid;
  gap: 8px;
  min-width: 0;
}
.rt-card {
  min-width: 0;
  border: 0;
  border-radius: 0;
  border-top: 1px solid var(--hig-separator);
  background: transparent;
  overflow: hidden;
}
.rt-card:first-child {
  border-top: 0;
}
.rt-card-head {
  padding: 10px 12px;
  border-bottom: 1px solid var(--hig-separator);
  color: var(--hig-text);
  font-size: 14px;
  font-weight: 600;
  line-height: 20px;
  overflow-wrap: anywhere;
}
.rt-card-fields {
  display: grid;
  gap: 8px 12px;
  margin: 0;
  padding: 10px 12px;
}
.rt-field {
  display: grid;
  grid-template-columns: 72px minmax(0, 1fr);
  gap: 8px;
  align-items: baseline;
  min-width: 0;
}
.rt-field dt {
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}
.rt-field dd {
  margin: 0;
  min-width: 0;
  color: var(--hig-text2);
  font-size: 12px;
  line-height: 18px;
  overflow-wrap: anywhere;
  word-break: break-word;
}
.rt-card-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 12px;
  padding: 12px 16px;
  border-top: 1px solid var(--hig-separator);
  background: var(--hig-content);
}
/* 该 span 由 h() 生成，挂的是 CellRender 的 scope，需 :deep()。 */
:deep(.rt-empty) {
  color: var(--hig-text3);
}
.rt-empty-state {
  padding: 24px 0;
}
</style>
