/**
 * 顶条面包屑的「对象父级」（帧 `screens.html` 7 处 `.crumb` 的口径）。
 *
 * 帧的口径：父级只能是**被管对象**，不是导航组名——
 *   L258「链路 全部链路」/ L528「链路 WAN1 电信 1000M」/ L780「链路 WAN1 设置」/
 *   L993「链路 · WAN1 质量」；L46 / L1168 / L1360 是单级页。
 *
 * 对象家页（T2–T5）落到哪一页就由哪一页在挂载时登记父级与自己的标题，
 * 卸载时清空——顶条不猜、不从路由名反推对象。没登记的页照旧出单级。
 */
import { ref } from "vue";

export const page_object = ref<{ parent: string; title: string } | null>(null);

export function set_page_object(parent: string, title: string) {
  page_object.value = { parent, title };
}

export function clear_page_object() {
  page_object.value = null;
}
