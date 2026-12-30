#!/usr/bin/env bash
# 失败提示只说一次：页面层不许自己写 `errorText()`，也不许把 take 到的错误再
# `message.error(errorText(...))` 弹一遍——拦截器（src/api/index.ts）已经按
# `error_id + args` 翻好并弹过，页面再弹就是同一次失败两条（N68 修的是两页，
# N69 扫的是全站剩下的九页）。
#
# 判据两条：
#   1. `src/` 下不许出现本地 `function errorText(`（统一走 `@/lib/http/error`）；
#   2. `src/` 下不许出现 `message.error(errorText(`（要补弹就 `notifyError(message, err)`）。
#
# 用法：
#   bash scripts/check_error_toast.sh            # 扫真仓
#   bash scripts/check_error_toast.sh --self-test # 造一条违规，证明这枚闸会红
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WEB="${ROOT}/landscape-webui/src"

scan() {
    local dir="$1"
    local bad=0
    if [[ ! -d "${dir}" ]]; then
        echo "扫描目录不存在：${dir}" >&2
        return 2
    fi
    # 本地 errorText 定义
    while IFS= read -r line; do
        [[ -z "${line}" ]] && continue
        echo "✗ 页面自己定义 errorText：${line#${ROOT}/}" >&2
        bad=1
    done < <(grep -rn --include='*.ts' --include='*.vue' -E 'function[[:space:]]+errorText[[:space:]]*\(' "${dir}" 2>/dev/null | grep -v 'lib/http/error' || true)
    # 页面再弹一遍
    while IFS= read -r line; do
        [[ -z "${line}" ]] && continue
        echo "✗ 页面重复弹失败：${line#${ROOT}/}" >&2
        bad=1
    done < <(grep -rn --include='*.ts' --include='*.vue' -E 'message[.]error\([[:space:]]*errorText[[:space:]]*\(' "${dir}" 2>/dev/null || true)
    return "${bad}"
}

if [[ "${1:-}" == "--self-test" ]]; then
    tmp="$(mktemp -d)"
    trap 'rm -rf "${tmp}"' EXIT
    cat >"${tmp}/Bad.vue" <<'EOF'
function errorText(error: unknown): string {
  return String(error);
}
async function save() {
  try { await api(); } catch (error) { message.error(errorText(error)); }
}
EOF
    if scan "${tmp}" >/dev/null 2>&1; then
        echo "✗ 自测失败：造了违规样本，判据却没红" >&2
        exit 1
    fi
    echo "✓ 自测通过：违规样本被判红"
fi

if scan "${WEB}"; then
    echo "✓ 失败提示只说一次：无本地 errorText、无重复弹窗"
    exit 0
fi

echo "" >&2
echo "✗ 失败提示判据未通过：本地 errorText → 改用 @/lib/http/error；重复弹窗 → notifyError(message, err)" >&2
exit 1
