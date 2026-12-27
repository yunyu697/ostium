/**
 * T2 清单行列定义。
 *
 * 放在 .ts 而不是 SFC 里：`<script setup>` 的类型导出会让 vue-tsc 在模板阶段
 * 报 TS1136（Property assignment expected），抽到独立文件后两边都干净。
 */
export type ListColumn = {
  key: string;
  label: string;
  /** CSS 轨道：`140px` 定宽、`minmax(0,1fr)` 弹性。缺省弹性。 */
  w?: string;
  align?: "left" | "right";
};
