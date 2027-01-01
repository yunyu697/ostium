#!/usr/bin/env bash
# 220 发布入口：一条命令做完「门禁章 → release 构建 → 部署」。
#
# 为什么要有这层：构建和部署是两条独立脚本，中间靠人记着"先跑门禁、再跑构建、
# 构建要 release profile、产物路径是 output/ostium-webserver-x86_64"。任何一步
# 靠人记，就会出现"门禁过了但上机的是另一份"。这里把三步串成一条，任一步失败即停。
#
# 关键约束（踩过的坑，别改）：
#   * libbpf-sys 的 build.rs 会调 make，仓库路径带空格（"Tyler Zhang"）必炸，
#     所以 release 构建只能在无空格副本 $CI_LOCAL_TREE（默认 ~/landscape-build）里做；
#   * 该副本没有 .git，提交号必须显式注入 LANDSCAPE_GIT_SHA，否则 /api/version 报 unknown；
#     脚本内也会读它（本脚本自己也常在副本里跑，那里 `git rev-parse` 只会得到 unknown）。
#   * 门禁章与原仓库 HEAD 绑定，构建也用同一个 HEAD 提交号，两边才对得上。
#
# 用法（在 WSL 里跑）：
#   bash scripts/release_220.sh                      # 门禁 + release 构建 + 部署
#   bash scripts/release_220.sh --web-only           # 页面批次：前端判据集 → 前端构建 → 只换静态（复用现役二进制）
#   bash scripts/release_220.sh --skip-ci            # 跳过门禁（会留痕，慎用）
#   bash scripts/release_220.sh --skip-build --bin <已有二进制>   # 只部署
#   bash scripts/release_220.sh --dry-run            # 只打印计划（透传给 deploy）
#   其余参数原样透传给 scripts/deploy_220.sh（--host / --password / --web / --check-only …）
set -uo pipefail

# 非交互 wsl/bash 不读 .bashrc / .profile，cargo/pnpm 都得自己补进 PATH（门禁脚本里也这么做）。
export PATH="${HOME}/.cargo/bin:${HOME}/opt/node/bin:${PATH}"
# eBPF 需要 clang 19+；CLANG 原先只写在 ~/.profile，非登录 shell 读不到，会让
# landscape-ebpf/build.rs 退回 clang 18 直接 panic。这里兜底，别再靠 shell 配置。
if [[ -z "${CLANG:-}" && -x /usr/bin/clang-19 ]]; then
    export CLANG=/usr/bin/clang-19
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TREE="${CI_LOCAL_TREE:-$HOME/landscape-build}"
# 日志写进仓库 target/ 而不是 /tmp：WSL 自行重启会把 /tmp 清空（DT-597），结论必须随仓库存活。
LOG="${ROOT}/target/release-220.log"
GATE_LOG="${ROOT}/target/release-220-gate.log"
mkdir -p "${ROOT}/target"
log_step() { printf '[%s] %s\n' "$(date -u +%H:%M:%SZ)" "$*" >> "${LOG}"; }
HEAD_SHA="${LANDSCAPE_GIT_SHA:-$(git -C "${ROOT}" rev-parse --short=9 HEAD 2>/dev/null || echo unknown)}"
SKIP_CI=0
SKIP_BUILD=0
WEB_ONLY=0
DRY_RUN=0
CHECK_ONLY=0
HOST="10.0.0.220"
PASS="123456"
BIN=""
WEB=""
PASSTHRU=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-ci) SKIP_CI=1; shift ;;
        --skip-build) SKIP_BUILD=1; shift ;;
        --web-only) WEB_ONLY=1; shift ;;
        --dry-run) DRY_RUN=1; PASSTHRU+=("$1"); shift ;;
        --check-only) CHECK_ONLY=1; PASSTHRU+=("$1"); shift ;;
        --host) HOST="${2:-}"; PASSTHRU+=("$1" "${2:-}"); shift 2 ;;
        --password) PASS="${2:-}"; PASSTHRU+=("$1" "${2:-}"); shift 2 ;;
        --bin) BIN="${2:-}"; shift 2 ;;
        -h|--help) sed -n '/^#!/d; /^#/p' "$0"; exit 0 ;;
        *) PASSTHRU+=("$1"); shift ;;
    esac
done

echo "[release] 仓库 ${ROOT}"
echo "[release] 提交 ${HEAD_SHA}；构建副本 ${TREE}"
log_step "start repo=${ROOT} head=${HEAD_SHA} tree=${TREE} skip_ci=${SKIP_CI} skip_build=${SKIP_BUILD}"

# 构建副本没有 .git，每次构建前都必须把源码同步成当前工作区；门禁跑在仓库里，
# 不会自动同步副本。D2 发布曾因此用 D1 的旧树构建，二进制却注入新 HEAD，`/api/version`
# 报出 `26.5.1 / git=69f2a91db` 的错标。
sync_tree() {
    # 在构建副本里跑发布时 ROOT 会等于 TREE，rsync 自己同步自己等于什么都没做，
    # 于是打出来的还是上一轮源码（L3 文案修补就这样漏进过一次包）。直接拒绝。
    if [[ "$(readlink -f "${ROOT}")" == "$(readlink -f "${TREE}")" ]]; then
        echo "[release] ROOT 与 TREE 是同一个目录（${TREE}）：请在仓库根跑 release_220.sh，不要在构建副本里跑" >&2
        log_step "sync_same_tree root=${ROOT} tree=${TREE}"
        exit 1
    fi
    echo "[1/3] 同步源码到构建副本 ${TREE}"
    # 同步实现统一在 wsl_sync_lib.sh：裸 tar 保留源 mtime，cargo 可能据此跳过重建，
    # 让发布出去的是旧代码。
    # shellcheck source=scripts/wsl_sync_lib.sh
    source "${ROOT}/scripts/wsl_sync_lib.sh"
    wsl_sync_tree "${ROOT}" "${TREE}" release || { echo "[release] 同步失败" >&2; log_step "sync FAIL"; exit 1; }

    local root_ver tree_ver
    root_ver="$(grep -m1 '^version' "${ROOT}/Cargo.toml")"
    tree_ver="$(grep -m1 '^version' "${TREE}/Cargo.toml")"
    [[ "${root_ver}" == "${tree_ver}" ]] || {
        echo "[release] 副本版本与仓库不一致：仓库 ${root_ver} / 副本 ${tree_ver}" >&2
        log_step "sync_mismatch root=${root_ver} tree=${tree_ver}"
        exit 1
    }
    log_step "sync tree ok ${root_ver}"
}

# 构建盘预检：2026-12-20 两次把宿主盘写满，门禁全部以 `Read-only file system` 假失败收场。
# 这里在跑门禁前先看剩余空间，不够就明确报错退出，不让 15 项门禁跑成一片红。
check_build_disk() {
    local avail_gb
    avail_gb="$(df -Pk / | awk 'NR==2 {print int($4/1024/1024)}')"
    echo "[release] 构建盘可用 ${avail_gb} GB"
    if [[ "${avail_gb}" -lt 20 ]]; then
        echo "[release] 构建盘剩余不足 20 GB，构建必然中途写满并让门禁假失败。" >&2
        echo "[release] 先在 Windows 侧跑：pwsh -File scripts\\wsl_disk_guard.ps1 -Maintain" >&2
        log_step "disk_preflight_fail avail_gb=${avail_gb}"
        exit 3
    fi
    log_step "disk_preflight ok avail_gb=${avail_gb}"
    check_host_disk
}

# 宿主侧体积守卫：guest 的 df 看的是虚盘容量（1007 GB），宿主 E: 被写满它照样报 786 GB 可用。
# 判据与 Windows 侧 scripts/wsl_disk_guard.ps1 同源：vhdx ≤ 65 GB、vhdx 所在卷剩余 ≥ 20 GB。
# 2026-12-31 的教训：这条限制原先只是「收尾要跑 guard」的口头约定，没接进发布链，
# 结果 vhdx 一路长到 174 GB、E: 只剩 5.9 MB，发布链在 cargo build 阶段直接失败、WSL 起不来。
check_host_disk() {
    local vhd=/mnt/e/WSL/ostium-build/ext4.vhdx
    if [[ ! -f "${vhd}" ]]; then
        echo "[release] 找不到 vhdx：${vhd}，宿主侧体积判据跳过" >&2
        return 0
    fi
    local vhd_gb host_free_gb
    vhd_gb="$(stat -c %s "${vhd}" | awk '{print int($1/1024/1024/1024)}')"
    host_free_gb="$(df -Pk /mnt/e | awk 'NR==2 {print int($4/1024/1024)}')"
    echo "[release] 宿主盘：vhdx=${vhd_gb} GB（上限 65），/mnt/e 剩余=${host_free_gb} GB（下限 20）"
    if [[ "${vhd_gb}" -gt 65 || "${host_free_gb}" -lt 20 ]]; then
        echo "[release] 宿主侧体积超限：vhdx 超过 65 GB 或 E: 剩余不足 20 GB，构建会中途写满宿主盘。" >&2
        echo "[release] 先在 Windows 侧跑：pwsh -File scripts\\wsl_disk_guard.ps1 -Maintain" >&2
        log_step "host_disk_preflight_fail vhd_gb=${vhd_gb} host_free_gb=${host_free_gb}"
        exit 3
    fi
    log_step "host_disk_preflight ok vhd_gb=${vhd_gb} host_free_gb=${host_free_gb}"
}

# 发布前现场前提（R-2d04028a）：carrier 测试历史（veth/admin down）必须在 220 上不可逆
# 清理并由重启复位；history.json 非空就拒绝发布，避免测试事件随正式包上线。
check_link_diag_history() {
    local mode=restart
    [[ "${WEB_ONLY}" -eq 1 ]] && mode=no-restart
    bash "${ROOT}/scripts/check_link_diag_history.sh" --host "${HOST}" --password "${PASS}" --mode "${mode}" || return 1
    log_step "link_history PASS mode=${mode}"
    return 0
}

if [[ "${DRY_RUN}" -eq 1 || "${CHECK_ONLY}" -eq 1 ]]; then
    log_step "link_history SKIP dry_run_or_check_only"
else
    check_link_diag_history || {
        echo "[release] carrier 测试历史未清，拒绝发布（先按上面的命令清理并重启 ostium）" >&2
        log_step "link_history FAIL mode=$([[ "${WEB_ONLY}" -eq 1 ]] && echo no-restart || echo restart)"
        exit 1
    }
fi
check_build_disk

# ---------- 1/3 门禁章 ----------
if [[ "${SKIP_CI}" -eq 1 ]]; then
    echo "[1/3] 跳过门禁（--skip-ci，部署日志会记 ci=skipped）"
    sync_tree
elif [[ "${WEB_ONLY}" -eq 1 ]]; then
    echo "[1/3] 前端判据集门禁（--web：不含 Rust，盖 web 章）"
    bash "${ROOT}/scripts/ci_local.sh" --web >"${GATE_LOG}" 2>&1
    rc=$?
    tail -3 "${GATE_LOG}"
    [[ ${rc} -eq 0 ]] || { echo "[release] 前端门禁未通过，停止（日志 ${GATE_LOG}）" >&2; log_step "web_gate FAIL rc=${rc}"; exit 1; }
    STAMP="${ROOT}/target/ci-local-stamp"
    [[ "$(sed -n 's/^web=//p' "${STAMP}" 2>/dev/null)" == "1" ]] || { echo "[release] 章不是 web 章，拒绝继续" >&2; exit 1; }
    STAMP_SHA="$(sed -n 's/^sha=//p' "${STAMP}")"
    [[ "${STAMP_SHA}" == "${HEAD_SHA}"* ]] || { echo "[release] web 章上提交 ${STAMP_SHA:0:9} 与 HEAD ${HEAD_SHA} 不一致" >&2; log_step "web_stamp_mismatch"; exit 1; }
    log_step "web_gate PASS sha=${STAMP_SHA:0:9} gates=$(sed -n 's/^gates=//p' "${STAMP}")"
    sync_tree
else
    echo "[1/3] 本地对等门禁（全量，全绿才盖章）"
    bash "${ROOT}/scripts/ci_local.sh" --strict >"${GATE_LOG}" 2>&1
    rc=$?
    tail -3 "${GATE_LOG}"
    [[ ${rc} -eq 0 ]] || { echo "[release] 门禁未通过，停止（日志 ${GATE_LOG}）" >&2; log_step "gate FAIL rc=${rc}"; exit 1; }
    STAMP="${ROOT}/target/ci-local-stamp"
    [[ -f "${STAMP}" ]] || { echo "[release] 没有生成门禁章" >&2; exit 1; }
    STAMP_SHA="$(sed -n 's/^sha=//p' "${STAMP}")"
    [[ "${STAMP_SHA}" == "${HEAD_SHA}"* ]] || { echo "[release] 章上提交 ${STAMP_SHA:0:9} 与 HEAD ${HEAD_SHA} 不一致" >&2; log_step "stamp_mismatch stamp=${STAMP_SHA:0:9}"; exit 1; }
    log_step "gate PASS sha=${STAMP_SHA:0:9}"
    sync_tree
fi

# ---------- 2/3 release 构建 ----------
if [[ ${WEB_ONLY} -eq 1 ]]; then
    [[ -d "${TREE}" ]] || { echo "[release] 构建副本不存在：${TREE}（先跑一次 scripts/ci_local.sh）" >&2; exit 1; }
    echo "[2/3] --web-only：只构建前端（副本内，输出 output/static），Rust 二进制不动"
    log_step "web-only web start sha=${HEAD_SHA}"
    ( cd "${TREE}" \
      && export SCRIPT_DIR="${TREE}" TARGET=x86_64 TARGET_ARCH=x86_64-unknown-linux-gnu \
         DOCKER_ARCH=amd64 BUILD_PROFILE=release LANDSCAPE_GIT_SHA="${HEAD_SHA}" \
      && source scripts/pnpm_cmd.sh && export -f pnpm_cmd \
      && bash scripts/build_webpage.sh ) || { echo "[release] 前端构建失败" >&2; log_step "web-only web FAIL"; exit 1; }
    WEB="${TREE}/output/static"
    [[ -f "${WEB}/index.html" ]] || { echo "[release] 前端产物缺失：${WEB}/index.html" >&2; log_step "web_missing"; exit 1; }
    log_step "web-only web ok index=$(sha256sum "${WEB}/index.html" | awk '{print $1}')"
elif [[ ${SKIP_BUILD} -eq 1 && -n "${BIN}" ]]; then
    echo "[2/3] 跳过构建，用给定二进制 ${BIN}"
elif [[ ${SKIP_BUILD} -eq 1 ]]; then
    echo "[2/3] --skip-build 但没给 --bin，拒绝继续" >&2; exit 2
else
    [[ -d "${TREE}" ]] || { echo "[release] 构建副本不存在：${TREE}（先跑一次 scripts/ci_local.sh）" >&2; exit 1; }
    echo "[2/3] 构建前端（副本内，输出 output/static）"
    log_step "web start"
    ( cd "${TREE}" \
      && export SCRIPT_DIR="${TREE}" TARGET=x86_64 TARGET_ARCH=x86_64-unknown-linux-gnu \
         DOCKER_ARCH=amd64 BUILD_PROFILE=release LANDSCAPE_GIT_SHA="${HEAD_SHA}" \
      && source scripts/pnpm_cmd.sh && export -f pnpm_cmd \
      && bash scripts/build_webpage.sh ) || { echo "[release] 前端构建失败" >&2; log_step "web FAIL"; exit 1; }
    WEB="${TREE}/output/static"
    [[ -f "${WEB}/index.html" ]] || { echo "[release] 前端产物缺失：${WEB}/index.html" >&2; log_step "web_missing"; exit 1; }
    log_step "web ok index=$(sha256sum "${WEB}/index.html" | awk '{print $1}')"
    echo "[2/3] cargo build --profile release（副本内，源码已同步到 ${HEAD_SHA}）"
    log_step "build start profile=release sha=${HEAD_SHA}"
    ( cd "${TREE}" \
      && export SCRIPT_DIR="${TREE}" TARGET=x86_64 TARGET_ARCH=x86_64-unknown-linux-gnu \
         DOCKER_ARCH=amd64 BUILD_PROFILE=release LANDSCAPE_GIT_SHA="${HEAD_SHA}" \
      && bash scripts/build_server.sh ) || { echo "[release] 构建失败" >&2; log_step "build FAIL"; exit 1; }
    BIN="${TREE}/output/ostium-webserver-x86_64"
    log_step "build ok bin=${BIN}"
fi

if [[ "${WEB_ONLY}" -eq 0 ]]; then
[[ -f "${BIN}" ]] || { echo "[release] 产物不存在：${BIN}" >&2; log_step "bin_missing ${BIN}"; exit 1; }
echo "[2/3] 产物 ${BIN}"
ls -l "${BIN}"
sha256sum "${BIN}"
log_step "bin $(ls -l "${BIN}" | awk '{print $5}') bytes sha=$(sha256sum "${BIN}" | awk '{print $1}')"
fi

# ---------- 3/3 部署 ----------
echo "[3/3] 委托 scripts/deploy_220.sh（门禁章 → 上传 → 备份 → 重启 → 复核）"
if [[ "${WEB_ONLY}" -eq 1 ]]; then
    # 这条通道不传二进制：deploy 侧会拿现役 sha256 与上一条部署记录比对，确认复用的就是那份官方产物。
    echo "[3/3] --web-only：只换静态，二进制按上一条部署记录的 sha 复用"
    bash "${ROOT}/scripts/deploy_220.sh" --web-only --web "${WEB}" --git "${HEAD_SHA}" "${PASSTHRU[@]+"${PASSTHRU[@]}"}"
    rc=$?
    log_step "web-only deploy rc=${rc}"
    exit ${rc}
fi
# --git 只在"这次真的按 HEAD 构建过"时才给：它表示"二进制必须由这个提交产出"。
# --skip-build 用的是别人给的二进制，它的来历未必是 HEAD，显式断言会把部署直接拦停
# （2026-12-09 实测：--skip-build 部署 e1dff48fe 的产物，显式 --git=HEAD 必然回滚）。
DEPLOY_ARGS=(--bin "${BIN}")
[[ -n "${WEB}" ]] && DEPLOY_ARGS+=(--web "${WEB}")
[[ ${SKIP_BUILD} -eq 0 ]] && DEPLOY_ARGS+=(--git "${HEAD_SHA}")
# 门禁章是 release_220 这一层跳过的；deploy_220 自己还会再查一次章。
# 不把 --skip-ci 透传下去，--skip-ci 构建出来的产物会被 deploy 的章检查直接拦停。
[[ ${SKIP_CI} -eq 1 ]] && DEPLOY_ARGS+=(--skip-ci)
bash "${ROOT}/scripts/deploy_220.sh" "${DEPLOY_ARGS[@]}" "${PASSTHRU[@]+"${PASSTHRU[@]}"}"
rc=$?
echo "[release] 部署返回码 ${rc}"
log_step "deploy rc=${rc}"
exit ${rc}
