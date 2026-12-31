<script setup lang="ts">
import { get_iface_cpu_balance, set_iface_cpu_balance } from "@/api/iface";
import { get_cpu_count } from "@/api/sys";
import { errorText } from "@/lib/http/error";
import type { IfaceCpuSoftBalance } from "@landscape-router/types/api/schemas";
import { ref, computed } from "vue";
import { useI18n } from "vue-i18n";

const show_model = defineModel<boolean>("show", { required: true });
const { t } = useI18n();
const loading = ref(false);
const props = defineProps<{
  iface_name: string;
}>();

const balance_config = ref<IfaceCpuSoftBalance>({
  xps: "",
  rps: "",
});

const cpu_count = ref(0);
const xps_selected_cores = ref<Set<number>>(new Set());
const rps_selected_cores = ref<Set<number>>(new Set());

/* 哪一侧写不进按网口记住：内核拒写（比如 virtio 网口写不进 `tx-0/xps_cpus`）时，
   只停用那一段，另一段照常能存。记录落 localStorage，重开弹窗/刷新页面都还记得，
   不必每回都先撞一次失败。 */
type BalanceSide = "xps" | "rps";
const UNAVAILABLE_CACHE_KEY = "landscape.cpu_balance.unavailable_sides";
const xps_blocked = ref(false);
const rps_blocked = ref(false);

function read_cache_map(): Record<string, BalanceSide[]> {
  try {
    const raw = localStorage.getItem(UNAVAILABLE_CACHE_KEY);
    const parsed = raw ? JSON.parse(raw) : {};
    return typeof parsed === "object" && parsed !== null ? parsed : {};
  } catch {
    return {};
  }
}

function cached_unavailable(iface_name: string): BalanceSide[] {
  const sides = read_cache_map()[iface_name];
  return Array.isArray(sides)
    ? sides.filter((s) => s === "xps" || s === "rps")
    : [];
}

function remember_unavailable(iface_name: string, sides: BalanceSide[]) {
  if (sides.length === 0) return;
  const map = read_cache_map();
  const merged = new Set<BalanceSide>([
    ...cached_unavailable(iface_name),
    ...sides,
  ]);
  map[iface_name] = [...merged];
  try {
    localStorage.setItem(UNAVAILABLE_CACHE_KEY, JSON.stringify(map));
  } catch {
    // 存不进就算了：本轮内存里的 blocked 标记照旧生效
  }
}

function apply_capability_cache() {
  const sides = cached_unavailable(props.iface_name);
  xps_blocked.value = sides.includes("xps");
  rps_blocked.value = sides.includes("rps");
}

/** 从 `iface.apply_failed` 的 `args.attr` 判出是哪一侧写不进；不是这类错误返回空。 */
function sides_from_error(body: any): BalanceSide[] {
  if (body?.error_id !== "iface.apply_failed") return [];
  const attr = String(body?.args?.attr ?? "");
  if (attr === "xps") return ["xps"];
  if (attr === "rps") return ["rps"];
  if (attr === "xps_rps") return ["xps", "rps"];
  return [];
}

// 计算 CPU 核心选择数组
const available_cores = computed(() => {
  return Array.from({ length: cpu_count.value }, (_, i) => i);
});

// 将选中核心转换为位掩码数值
function coresToBitmask(selected_cores: Set<number>): string {
  if (selected_cores.size === 0) return "0";

  let bitmask = BigInt(0);
  selected_cores.forEach((core) => {
    bitmask |= BigInt(1) << BigInt(core);
  });
  return bitmask.toString(16);
}

// 将位掩码数值转换为选中核心
function bitmaskToCores(bitmask_str: string): Set<number> {
  const cores = new Set<number>();
  if (!bitmask_str) return cores;

  try {
    // 兼容可能带有 0x 前缀或纯 16 进制字符串
    const hex_str = bitmask_str.startsWith("0x")
      ? bitmask_str
      : "0x" + bitmask_str;
    const bitmask = BigInt(hex_str);

    if (bitmask === BigInt(0)) return cores;

    for (let i = 0; i < cpu_count.value; i++) {
      if (bitmask & (BigInt(1) << BigInt(i))) {
        cores.add(i);
      }
    }
  } catch (e) {
    console.error(t("interface.console_parse_bitmask_failed"), e);
  }
  return cores;
}

// 切换核心选择状态
function toggleCore(core: number, type: "xps" | "rps") {
  const selected_cores =
    type === "xps" ? xps_selected_cores : rps_selected_cores;
  if (selected_cores.value.has(core)) {
    selected_cores.value.delete(core);
  } else {
    selected_cores.value.add(core);
  }
}

async function get_current_config() {
  apply_capability_cache();
  try {
    // 获取 CPU 核心数
    cpu_count.value = await get_cpu_count();

    // 获取当前配置
    let data = await get_iface_cpu_balance(props.iface_name);
    if (data) {
      balance_config.value = data;

      // 解析当前配置到核心选择
      xps_selected_cores.value = bitmaskToCores(data.xps);
      rps_selected_cores.value = bitmaskToCores(data.rps);
    }
  } catch (error) {
    console.error(t("interface.console_get_config_failed"), error);
  }
}

/** 只写还能写的那一半：跳过的侧传空串＝后端这一侧不动。 */
async function submit_balance(skip: BalanceSide[]) {
  await set_iface_cpu_balance(
    props.iface_name,
    {
      xps: skip.includes("xps") ? "" : coresToBitmask(xps_selected_cores.value),
      rps: skip.includes("rps") ? "" : coresToBitmask(rps_selected_cores.value),
    },
    { silent: true },
  );
}

function side_label(sides: BalanceSide[]): string {
  return sides.map((s) => (s === "xps" ? "XPS" : "RPS")).join(" / ");
}

async function save_config() {
  const cached = cached_unavailable(props.iface_name);
  if (cached.length === 2) {
    // 两侧都写不进：没有可写的目标，别发一个什么都不改的请求冒充成功
    window.$message?.error(t("network.iface_cpu_balance.both_unsupported"));
    return;
  }
  loading.value = true;
  try {
    // 先按已知能力提一次（首次开卡时是空的，正常网卡一次就成）
    try {
      await submit_balance(cached);
      show_model.value = false;
      window.$message?.success(
        cached.length === 0
          ? t("network.iface_cpu_balance.saved")
          : t("network.iface_cpu_balance.saved_partial", {
              side: side_label(cached),
            }),
      );
      return;
    } catch (error) {
      // 内核拒写某一侧：记住是哪一段，就地只提还能写的那一半——用户点一次就落库
      const learned = sides_from_error(error);
      if (learned.length === 0) throw error;
      const skip = [...new Set([...cached, ...learned])];
      remember_unavailable(props.iface_name, learned);
      apply_capability_cache();
      if (skip.length === 2) throw error;
      await submit_balance(skip);
      show_model.value = false;
      window.$message?.success(
        t("network.iface_cpu_balance.saved_partial", {
          side: side_label(skip),
        }),
      );
    }
  } catch (error) {
    // 拦截器按 error_id 翻不出这条就自己补一条（silent 请求不弹提示）
    window.$message?.error(errorText(error));
  } finally {
    loading.value = false;
  }
}

// 重置配置
function reset_config() {
  xps_selected_cores.value.clear();
  rps_selected_cores.value.clear();
}

// 设置 XPS 为 0
function setXpsToZero() {
  xps_selected_cores.value.clear();
}

// 设置 RPS 为 0
function setRpsToZero() {
  rps_selected_cores.value.clear();
}
</script>

<template>
  <n-modal
    :auto-focus="false"
    v-model:show="show_model"
    @after-enter="get_current_config"
  >
    <n-card
      style="width: 700px; max-width: calc(100vw - 24px)"
      :title="t('network.iface_cpu_balance.title')"
      :bordered="false"
      size="small"
      role="dialog"
      aria-modal="true"
    >
      <n-flex vertical>
        <n-alert type="info">
          {{ t("network.iface_cpu_balance.intro") }}
          <br />
          <strong>{{ t("network.iface_cpu_balance.hint_prefix") }}</strong>
          {{ t("network.iface_cpu_balance.hint_suffix") }}
        </n-alert>

        <!-- CPU 核心选择区域 -->
        <div v-if="cpu_count > 0">
          <div class="core-selection-section">
            <h4>{{ t("network.iface_cpu_balance.tx_title") }}</h4>
            <n-alert v-if="xps_blocked" type="warning" :bordered="false">
              {{ t("network.iface_cpu_balance.tx_unsupported") }}
            </n-alert>
            <n-space v-if="!xps_blocked" wrap>
              <n-tag
                :type="xps_selected_cores.size === 0 ? 'warning' : 'default'"
                @click="setXpsToZero"
                checkable
                :checked="xps_selected_cores.size === 0"
              >
                {{ t("network.iface_cpu_balance.set_zero") }}
              </n-tag>
              <n-tag
                v-for="core in available_cores"
                :key="`xps-${core}`"
                :type="xps_selected_cores.has(core) ? 'primary' : 'default'"
                @click="toggleCore(core, 'xps')"
                checkable
                :checked="xps_selected_cores.has(core)"
              >
                CPU {{ core }}
              </n-tag>
            </n-space>
            <div v-if="!xps_blocked" class="selection-summary">
              <n-text depth="3">
                {{ t("network.iface_cpu_balance.selected") }}:
                {{
                  Array.from(xps_selected_cores)
                    .sort((a, b) => a - b)
                    .join(", ") || t("network.iface_cpu_balance.none")
                }}
                ({{ t("network.iface_cpu_balance.bitmask") }}: 0x{{
                  coresToBitmask(xps_selected_cores)
                }})
              </n-text>
            </div>
          </div>

          <n-divider />

          <div class="core-selection-section">
            <h4>{{ t("network.iface_cpu_balance.rx_title") }}</h4>
            <n-alert v-if="rps_blocked" type="warning" :bordered="false">
              {{ t("network.iface_cpu_balance.rx_unsupported") }}
            </n-alert>
            <n-space v-if="!rps_blocked" wrap>
              <n-tag
                :type="rps_selected_cores.size === 0 ? 'warning' : 'default'"
                @click="setRpsToZero"
                checkable
                :checked="rps_selected_cores.size === 0"
              >
                {{ t("network.iface_cpu_balance.set_zero") }}
              </n-tag>
              <n-tag
                v-for="core in available_cores"
                :key="`rps-${core}`"
                :type="rps_selected_cores.has(core) ? 'primary' : 'default'"
                @click="toggleCore(core, 'rps')"
                checkable
                :checked="rps_selected_cores.has(core)"
              >
                CPU {{ core }}
              </n-tag>
            </n-space>
            <div v-if="!rps_blocked" class="selection-summary">
              <n-text depth="3">
                {{ t("network.iface_cpu_balance.selected") }}:
                {{
                  Array.from(rps_selected_cores)
                    .sort((a, b) => a - b)
                    .join(", ") || t("network.iface_cpu_balance.none")
                }}
                ({{ t("network.iface_cpu_balance.bitmask") }}: 0x{{
                  coresToBitmask(rps_selected_cores)
                }})
              </n-text>
            </div>
          </div>
        </div>

        <div v-else>
          <n-spin size="small" />
          {{ t("network.iface_cpu_balance.loading_cpu") }}
        </div>
      </n-flex>

      <template #footer>
        <n-flex justify="space-between" style="width: 100%">
          <n-button @click="reset_config">
            {{ t("network.iface_cpu_balance.reset") }}
          </n-button>
          <n-space>
            <n-button @click="show_model = false">
              {{ t("network.iface_cpu_balance.cancel") }}
            </n-button>
            <n-button
              :loading="loading"
              :disabled="xps_blocked && rps_blocked"
              round
              type="primary"
              @click="save_config"
            >
              {{ t("network.iface_cpu_balance.save") }}
            </n-button>
          </n-space>
        </n-flex>
      </template>
    </n-card>
  </n-modal>
</template>

<style scoped>
.core-selection-section {
  margin-bottom: 20px;
}

.core-selection-section h4 {
  margin-bottom: 12px;
  font-size: 14px;
  font-weight: 600;
}

.selection-summary {
  margin-top: 8px;
  font-size: 12px;
}

/* 标签样式优化 */
:deep(.n-tag) {
  cursor: pointer;
  transition: all 0.2s ease;
  margin: 2px;
}

:deep(.n-tag:hover) {
  transform: translateY(-1px);
}

:deep(.n-tag.n-tag--checkable) {
  user-select: none;
}

/* 按钮样式优化 */
:deep(.n-button) {
  transition: all 0.2s ease;
}
</style>
