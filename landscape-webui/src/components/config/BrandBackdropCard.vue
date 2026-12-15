<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useLoginBgStore } from "@/stores/login_bg";
import { BRAND_BACKDROPS } from "@/lib/brandBackdrops";

const { t } = useI18n();
const bg = useLoginBgStore();

const brands = computed(() =>
  BRAND_BACKDROPS.map((b) => ({ ...b, label: t(b.nameKey) })),
);

function pickBrand(id: (typeof BRAND_BACKDROPS)[number]["id"]) {
  bg.save({ ...bg.cfg, mode: "brand", image: id });
}
</script>

<template>
  <n-card :title="t('config.background_brand_title')">
    <div class="bd-grid" role="group">
      <button
        v-for="b in brands"
        :key="b.id"
        type="button"
        class="bd-tile"
        :class="{ on: bg.cfg.mode === 'brand' && bg.cfg.image === b.id }"
        :aria-label="b.label"
        @click="pickBrand(b.id)"
      >
        <img :src="b.src" alt="" />
        <span class="bd-tile__name">{{ b.label }}</span>
      </button>
    </div>
  </n-card>
</template>

<style scoped>
.bd-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
}
.bd-tile {
  position: relative;
  display: block;
  padding: 0;
  border: 1px solid var(--hig-separator);
  border-radius: 10px;
  overflow: hidden;
  background: var(--hig-subtle);
  cursor: pointer;
}
.bd-tile img {
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  object-fit: cover;
}
.bd-tile__name {
  position: absolute;
  left: 8px;
  bottom: 7px;
  padding: 2px 7px;
  border-radius: 6px;
  background: rgba(7, 14, 22, 0.56);
  color: #fff;
  font-size: 11px;
  line-height: 15px;
  backdrop-filter: blur(6px);
}
.bd-tile.on {
  border-color: var(--hig-accent);
  box-shadow: 0 0 0 2px var(--hig-selected);
}
.bd-tile:hover {
  border-color: var(--hig-accent);
}
@media (max-width: 900px) {
  .bd-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
}
</style>
