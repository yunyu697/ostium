<script lang="ts" setup>
/**
 * T2 清单页的右侧详情抽屉（C23）。
 * 为什么单独抽出来：设备页、Flow 页、NAT、局域网设备、后续 T3–T7 都要同一只抽屉，
 * 每页手搓一套栏头/中段/底栏就会各自跑偏（历史上就出过"左缘色条 + 一行说明"冒充面板）。
 * 高度行为：栏头 56 / 中段自滚 / 底栏 60 固定出口 —— 出口永远在视野内。
 */
import { Close } from "@vicons/carbon";

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    sub?: string;
    /** 标题右侧的状态点与文字；不传则不画 */
    tone?: "ok" | "warn" | "bad" | "off";
    state?: string;
  }>(),
  { sub: "", tone: undefined, state: "" },
);

const emit = defineEmits<{ (e: "close"): void }>();
</script>

<template>
  <aside v-if="props.open" class="list-drawer">
    <div class="list-drawer__head">
      <span class="list-drawer__title">{{ props.title }}</span>
      <span v-if="props.sub" class="list-drawer__sep" aria-hidden="true"
        >·</span
      >
      <span v-if="props.sub" class="list-drawer__sub">{{ props.sub }}</span>
      <span
        v-if="props.state"
        class="list-st list-drawer__state"
        :class="{
          'is-off': props.tone === 'off',
          'is-warn': props.tone === 'warn',
          'is-bad': props.tone === 'bad',
        }"
        >{{ props.state }}</span
      >
      <button
        class="list-drawer__close"
        :aria-label="'close'"
        @click="emit('close')"
      >
        <Close />
      </button>
    </div>

    <div class="list-drawer__body">
      <slot />
    </div>

    <div v-if="$slots.footer" class="list-drawer__foot">
      <slot name="footer" />
    </div>
  </aside>
</template>
