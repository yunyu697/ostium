<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useMessage } from "naive-ui";
import { toRaw } from "vue";

import { update_wan_link } from "@/api/services/wan_link";
import { WanLink } from "@/lib/wan/wan_link";
import {
  link_identity_dirty,
  link_identity_draft,
  link_identity_view,
  type LinkIdentityDraft,
} from "@/lib/topology/object_ops";
import { useIfaceNodeStore } from "@/stores/iface_node";
import { useWanLinkStore } from "@/stores/wan_link";

const props = defineProps<{ link: WanLink }>();
const emit = defineEmits<{ saved: [] }>();

const { t } = useI18n();
const message = useMessage();
const wanLinkStore = useWanLinkStore();
const ifaceNodeStore = useIfaceNodeStore();

const draft = ref<LinkIdentityDraft>(link_identity_draft(props.link));
const saving = ref(false);
const save_error = ref("");

function reset_draft() {
  draft.value = link_identity_draft(props.link);
  save_error.value = "";
}

watch(
  () => [
    props.link.id,
    props.link.isp,
    props.link.rated_mbps,
    props.link.update_at,
  ],
  reset_draft,
  { immediate: true },
);

const link_name = computed(
  () => props.link.name || props.link.section_iface_name() || props.link.id,
);

const view = computed(() => link_identity_view(draft.value));
const validation_error = computed(() => {
  if (view.value === "invalid_isp") {
    return t("topology.link_ops.invalid_isp");
  }
  if (view.value === "invalid_rated") {
    return t("topology.link_ops.invalid_rated");
  }
  return "";
});
const dirty = computed(() => link_identity_dirty(props.link, draft.value));
const shown_error = computed(() => validation_error.value || save_error.value);
const can_save = computed(
  () => dirty.value && !saving.value && validation_error.value === "",
);

async function save() {
  const next_view = link_identity_view(draft.value);
  if (typeof next_view === "string" || saving.value) {
    return;
  }
  saving.value = true;
  save_error.value = "";
  try {
    const next = new WanLink(structuredClone(toRaw(props.link)));
    next.isp = next_view.isp;
    next.rated_mbps = next_view.rated_mbps;
    const saved = await update_wan_link(next);
    await Promise.all([
      wanLinkStore.UPDATE_INFO(),
      ifaceNodeStore.UPDATE_INFO(),
    ]);
    const readback = wanLinkStore.links.find((item) => item.id === saved.id);
    if (
      readback === undefined ||
      (readback.isp ?? "") !== next_view.isp ||
      (readback.rated_mbps ?? 0) !== next_view.rated_mbps
    ) {
      throw new Error(t("topology.link_ops.readback_failed"));
    }
    message.success(t("topology.link_ops.saved"));
    emit("saved");
  } catch (error: unknown) {
    const text =
      typeof error === "object" &&
      error !== null &&
      "message" in error &&
      typeof (error as { message?: unknown }).message === "string"
        ? (error as { message: string }).message
        : String(error);
    save_error.value = t("topology.link_ops.failed", { message: text });
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <section
    class="ifsec linkops"
    data-testid="topology-link-ops"
    :data-link-id="link.id"
  >
    <h4 class="ifsec-t">
      {{ t("topology.link_ops.title") }}
      <span class="ifsec-n">{{ link_name }}</span>
    </h4>
    <div class="linkops__row">
      <label class="linkops__field">
        <span class="linkops__label">{{
          t("topology.link_ops.isp")
        }}</span>
        <input
          v-model="draft.isp"
          class="linkops__input"
          type="text"
          maxlength="16"
          :aria-label="t('topology.link_ops.isp')"
          :placeholder="t('topology.link_ops.isp_ph')"
          data-testid="topology-link-isp"
        />
      </label>
      <label class="linkops__field">
        <span class="linkops__label">{{
          t("topology.link_ops.rated")
        }}</span>
        <span class="linkops__rated">
          <input
            v-model="draft.rated_mbps"
            class="linkops__input"
            type="text"
            inputmode="numeric"
            :aria-label="t('topology.link_ops.rated')"
            placeholder="—"
            data-testid="topology-link-rated"
          />
          <span class="linkops__unit">{{ t("topology.link_ops.rated_unit") }}</span>
        </span>
      </label>
    </div>
    <div class="linkops__foot">
      <button
        type="button"
        class="linkops__btn pri"
        :disabled="!can_save"
        data-testid="topology-link-save"
        @click="save"
      >
        {{
          saving
            ? t("topology.link_ops.saving")
            : t("topology.link_ops.save")
        }}
      </button>
      <button
        type="button"
        class="linkops__btn"
        :disabled="saving || !dirty"
        data-testid="topology-link-cancel"
        @click="reset_draft"
      >
        {{ t("topology.link_ops.cancel") }}
      </button>
      <span
        class="linkops__state"
        :data-tone="shown_error ? 'err' : dirty ? 'warn' : 'ok'"
        data-testid="topology-link-state"
      >
        {{
          shown_error
            ? shown_error
            : dirty
              ? t("topology.link_ops.unsaved")
              : t("topology.link_ops.clean")
        }}
      </span>
    </div>
    <p class="linkops__note">{{ t("topology.link_ops.note") }}</p>
  </section>
</template>

<style scoped>
.linkops {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 10px;
  padding-top: 14px;
  border-top: 1px solid var(--hig-separator);
}

.ifsec-t {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin: 0;
  color: var(--hig-text);
  font-size: 13px;
  font-weight: 600;
  line-height: 20px;
}

.ifsec-n {
  min-width: 0;
  overflow: hidden;
  color: var(--hig-text3);
  font-size: 11.5px;
  font-weight: 400;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.linkops__row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 8px;
}

.linkops__field {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 4px;
}

.linkops__label {
  color: var(--hig-text3);
  font-size: 11.5px;
  line-height: 16px;
}

.linkops__rated {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
}

.linkops__input {
  width: 100%;
  min-width: 0;
  height: 32px;
  box-sizing: border-box;
  padding: 0 10px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  color: var(--hig-text);
  font: inherit;
  font-size: 13px;
}

.linkops__input:focus-visible {
  outline: 2px solid var(--hig-accent);
  outline-offset: 1px;
  border-color: var(--hig-accent);
}

.linkops__unit {
  flex: none;
  color: var(--hig-text3);
  font-size: 11.5px;
}

.linkops__foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.linkops__btn {
  display: inline-flex;
  height: 32px;
  align-items: center;
  justify-content: center;
  padding: 0 12px;
  border: 1px solid var(--hig-separator);
  border-radius: var(--hig-r-ctl);
  background: var(--hig-card);
  color: var(--hig-text);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
}

.linkops__btn.pri {
  border-color: var(--m3-primary);
  background: var(--m3-primary);
  color: var(--m3-on-primary);
}

.linkops__btn:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.linkops__btn:focus-visible {
  outline: 2px solid var(--hig-accent);
  outline-offset: 1px;
}

.linkops__state {
  min-width: 0;
  flex: 1 1 100%;
  color: var(--hig-text3);
  font-size: 11.5px;
  line-height: 16px;
  overflow-wrap: anywhere;
}

.linkops__state[data-tone="ok"] {
  color: var(--hig-ok);
}

.linkops__state[data-tone="warn"] {
  color: var(--hig-warn);
}

.linkops__state[data-tone="err"] {
  color: var(--hig-err);
}

.linkops__note {
  margin: 0;
  color: var(--hig-text3);
  font-size: 11px;
  line-height: 16px;
}
</style>
