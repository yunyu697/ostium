#!/usr/bin/env bash
# 220 部署入口：门禁章 → 上传 → 重启 → 复核（远端 sha256 + /api/version），一页日志可回溯。
#
# 为什么要有这条入口：以前"上机"是一串临时 ssh/scp 命令，改完代码忘了跑门禁也能推上去，
# 事后还得靠 `ls -l` 和人工 sha256 判断到底上了没上。现在部署只认 `ci_local.sh --strict`
# 全量全绿写下的章（target/ci-local-stamp），章里带提交号，所以"门禁过的"和"上机的"是同一份。
#
# 用法（在 WSL 里跑）：
#   bash scripts/deploy_220.sh --bin ~/landscape-build/target/release/ostium-webserver
#   bash scripts/deploy_220.sh --bin <bin> --web ~/landscape-build/landscape-webui/dist
#   可选：--host 10.0.0.220（默认）、--password 123456（默认，走 SSHPASS 环境变量）
#         --git <短 sha>（默认取当前 HEAD）、--skip-ci（跳过门禁章，日志留痕）、--dry-run
#         --prune-static（默认开；配合 --web 按引用闭包删孤儿）、--keep-orphans（关掉自动清理）
#         --check-only（只读体检通道与现役版本）、--rollback-test（部署成功后走一次真回滚再退出 3）
#
# 重启即断网：ostium 是路由器本体，`systemctl restart` 会重置接口，ssh 一定掉线一次。
# 所以"重启后检查"不能是一次同步 ssh，必须按 3s 间隔重连轮询（默认 20 次）；回滚也不能
# 直接覆盖正在运行的文件（会 ETXTBSY），必须 stop → cp → start。
#
# 只换前端别走这里：`ServeDir` 每请求读盘，`scripts/web_hotswap.sh --web <dist>` 直接替换
# `static/` 并自校验，不需要重启（台账 DP-115 / v6-lan-decision.md §3）。
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="10.0.0.220"
PASS="123456"
API_PORT="${API_PORT:-443}"
BIN=""
WEB=""
GIT_SHA=""
SKIP_CI=0
DRY_RUN=0
CHECK_ONLY=0
ROLLBACK_TEST=0
PRUNE_STATIC=1
# --web-only：只换静态页、不传二进制、不重启服务。配套条件是：
#   ① 门禁章必须是 web 章（full=0 web=1），且章上的提交与 --git 一致；
#   ② 远端现役二进制的 sha256 必须与 deploy-history 上一条记录逐位相同
#      ——证明这次复用的就是上次那份官方产物，而不是"谁也不知道哪来的二进制"。
# 之所以要第②条：页面批次不重编 Rust，若允许随便给个二进制，等于把「上机的是官方构建」
# 这条铁律换成口头承诺。
WEB_ONLY=0
SELFCHECK_CLASSIFY=""
WAIT_TRIES="${WAIT_TRIES:-12}"
API_TRIES="${API_TRIES:-1}"  # 保留变量仅为日志兼容
HOME_DIR="/root/.ostium"
STAMP="${ROOT}/target/ci-local-stamp"
DEPLOY_LOG="${ROOT}/target/deploy-history.log"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --bin) BIN="${2:-}"; shift 2 ;;
        --web) WEB="${2:-}"; shift 2 ;;
        --host) HOST="${2:-}"; shift 2 ;;
        --password) PASS="${2:-}"; shift 2 ;;
        --git) GIT_SHA="${2:-}"; GIT_EXPLICIT=1; shift 2 ;;
        --skip-ci) SKIP_CI=1; shift ;;
        --web-only) WEB_ONLY=1; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        --check-only) CHECK_ONLY=1; shift ;;
        --rollback-test) ROLLBACK_TEST=1; shift ;;
        --prune-static) PRUNE_STATIC=1; shift ;;
        --keep-orphans) PRUNE_STATIC=0; shift ;;
        --selfcheck-classify) SELFCHECK_CLASSIFY="${2:-}"; shift 2 ;;
        -h|--help) sed -n '/^#!/d; /^#/p' "$0"; exit 0 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

[[ -n "${GIT_SHA}" ]] || GIT_SHA="$(git -C "${ROOT}" rev-parse --short=9 HEAD 2>/dev/null || echo unknown)"

# ---------- 静态页自检判定器 ----------
# 真实部署时喂远端体检输出；--selfcheck-classify <file> 时喂构造样本。
# 单独抽出来是为了让「引用缺失 → STATIC_BAD=1 → 退出码 1」这条接线有可复现证据，
# 不用靠肉眼读代码（此前分母统计写错过一次，见 DT-63x）。
STATIC_CHECK="skip"
STATIC_BAD=0
classify_static_output() {
    local out="${1//$'\r'/}"
    if [[ -z "${out}" ]]; then
        STATIC_CHECK="unreadable"
        echo "[selfcheck] 静态页体检读不到输出，记 unreadable" >&2
        return 1
    fi
    local miss orph
    miss="$(printf '%s\n' "${out}" | grep -c '^REF missing' || true)"
    orph="$(printf '%s\n' "${out}" | grep -c '^ORPHAN' || true)"
    STATIC_CHECK="missing:${miss} orphan:${orph}"
    echo "[selfcheck] 静态页：引用缺失 ${miss} 项 / 孤儿 ${orph} 项"
    if [[ "${miss:-1}" -ne 0 ]]; then
        echo "[selfcheck] 线上静态页有引用缺失，页面会坏（部署记录会写 static_check=${STATIC_CHECK}）" >&2
        STATIC_BAD=1
        return 1
    fi
    return 0
}

if [[ -n "${SELFCHECK_CLASSIFY}" ]]; then
    classify_static_output "$(cat "${SELFCHECK_CLASSIFY}")" || true
    if [[ "${STATIC_BAD}" -eq 0 ]]; then
        echo "[selfcheck] 判定结果 static_check=${STATIC_CHECK} exit=0"
        exit 0
    fi
    echo "[selfcheck] 判定结果 static_check=${STATIC_CHECK} exit=1" >&2
    exit 1
fi

# ---------- 关卡：门禁章 ----------
if [[ "${SKIP_CI}" -eq 1 ]]; then
    echo "[ci] --skip-ci：跳过门禁章（未校验 ${STAMP}）"
    CI_LINE="ci=skipped"
elif [[ ! -f "${STAMP}" ]]; then
    echo "[ci] 拒绝部署：没有门禁章 ${STAMP}" >&2
    echo "     先跑 bash scripts/ci_local.sh --strict（全量全绿才盖章）；确实要跳过请加 --skip-ci" >&2
    exit 1
else
    STAMP_RESULT="$(sed -n 's/^result=//p' "${STAMP}")"
    STAMP_SHA="$(sed -n 's/^sha=//p' "${STAMP}")"
    STAMP_GATES="$(sed -n 's/^gates=//p' "${STAMP}")"
    STAMP_TIME="$(sed -n 's/^time=//p' "${STAMP}")"
    STAMP_FULL="$(sed -n 's/^full=//p' "${STAMP}")"
    STAMP_WEB="$(sed -n 's/^web=//p' "${STAMP}")"
    if [[ "${STAMP_RESULT}" != "pass" ]]; then
        echo "[ci] 拒绝部署：章上结果不是 pass（${STAMP_RESULT:-空}）" >&2; exit 1
    fi
    if [[ "${WEB_ONLY}" -eq 1 ]]; then
        # web-only 只认 web 章；拿全量章来跑 web-only 也拒绝——那枚章说的是"这份 Rust 也过了"，
        # 而本通道压根不传二进制，掺在一起会让部署记录说谎。
        [[ "${STAMP_WEB}" == "1" ]] || {
            echo "[ci] 拒绝部署：--web-only 需要 web 章（full=0 web=1），章上是 full=${STAMP_FULL:-?} web=${STAMP_WEB:-?}" >&2
            echo "     先跑 bash scripts/ci_local.sh --web" >&2
            exit 1
        }
        if ! [[ "${STAMP_GATES:-}" =~ ^[0-9]+$ ]] || [[ "${STAMP_GATES}" -lt 4 ]]; then
            echo "[ci] 拒绝部署：web 章只跑了 ${STAMP_GATES:-?} 项前端判据，少于 4 项视为空章" >&2; exit 1
        fi
        [[ "${STAMP_SHA}" == "${GIT_SHA}"* ]] || {
            echo "[ci] 拒绝部署：web 章对应提交 ${STAMP_SHA:0:9}、期望 ${GIT_SHA}——静态页不是这份过闸的前端" >&2
            echo "     先重跑 bash scripts/ci_local.sh --web，或改成正确的 --git" >&2
            exit 1
        }
        echo "[ci] web 门禁章 OK：sha=${STAMP_SHA:0:9} gates=${STAMP_GATES} time=${STAMP_TIME}（不含 Rust）"
        CI_LINE="ci=web sha=${STAMP_SHA:0:9} gates=${STAMP_GATES} time=${STAMP_TIME}"
    else
    # 项数以 ci_local.sh 盖章时写的为准（那边加了门禁这里不用改）；这里只挡
    # 「明显少跑」的章（历史负例 gates=5）。真正「全量」判据是 ci_local 的盖章条件：
    # 有 SKIP 或未跑项它根本不写章。
    [[ "${STAMP_WEB}" == "1" ]] && {
        echo "[ci] 拒绝部署：章是 web 章（不含 Rust），但它不能用来部署二进制" >&2
        echo "     这次要换二进制，请跑 bash scripts/ci_local.sh --strict 拿全量章" >&2
        exit 1
    }
    if ! [[ "${STAMP_GATES:-}" =~ ^[0-9]+$ ]] || [[ "${STAMP_GATES}" -lt 11 ]]; then
        echo "[ci] 拒绝部署：章上只跑了 ${STAMP_GATES:-?} 项门禁，不是全量" >&2; exit 1
    fi
    if [[ "${STAMP_SHA}" != "${GIT_SHA}"* ]]; then
        # 章可以是较早提交：只要之后只动过文档/纯文本（与 CI 的 paths-ignore 同口径），代码面就没变。
        # 否则每次文档提交都会让章失效，逼着为一份没变的代码重跑十分钟门禁。
        AFTER_DOCS="$(git -C "${ROOT}" diff --name-only "${STAMP_SHA:0:9}..${GIT_SHA}" 2>/dev/null || true)"
        if [[ -n "${AFTER_DOCS}" ]] && ! printf '%s\n' "${AFTER_DOCS}" | grep -qvE '^(docs/|.*\.md$)'; then
            echo "[ci] 章对应 ${STAMP_SHA:0:9}，之后仅文档变更（$(printf '%s\n' "${AFTER_DOCS}" | wc -l) 个文件），代码面相同，接受"
        else
            echo "[ci] 拒绝部署：章对应提交 ${STAMP_SHA:0:9}、期望 ${GIT_SHA}——门禁过的不是这份代码" >&2
            printf '     %s\n' ${AFTER_DOCS:+"${AFTER_DOCS}"} >&2
            echo "     先重跑 bash scripts/ci_local.sh --strict，或改成正确的 --git" >&2
            exit 1
        fi
    fi
    echo "[ci] 门禁章 OK：sha=${STAMP_SHA:0:9} gates=${STAMP_GATES} time=${STAMP_TIME}"
    CI_LINE="ci=pass sha=${STAMP_SHA:0:9} gates=${STAMP_GATES} time=${STAMP_TIME}"
    fi
fi

if [[ "${WEB_ONLY}" -eq 1 ]]; then
    [[ -n "${WEB}" ]] || { echo "--web-only 必须给 --web（静态目录）" >&2; exit 2; }
    BIN=""  # 本通道不传二进制，显式清空，后面所有 bin 相关分支都按空值走
else
    [[ -n "${BIN}" || "${DRY_RUN}" -eq 1 || "${CHECK_ONLY}" -eq 1 ]] || { echo "必须给 --bin（或用 --dry-run 只看计划 / --check-only 只体检）" >&2; exit 2; }
fi
if [[ -n "${BIN}" && ! -f "${BIN}" ]]; then echo "二进制不存在：${BIN}" >&2; exit 2; fi
if [[ -n "${WEB}" && ! -d "${WEB}" ]]; then echo "前端目录不存在：${WEB}" >&2; exit 2; fi
# 自动清理孤儿默认开，但只作用于 --web：没有前端目录就没有孤儿可删，不算错。
if [[ "${PRUNE_STATIC}" -eq 1 && -z "${WEB}" ]]; then PRUNE_STATIC=0; fi

BIN_SHA="$(sha256sum "${BIN}" 2>/dev/null | cut -d' ' -f1)"
BIN_BYTES="$(stat -c %s "${BIN}" 2>/dev/null || echo '?')"
REMOTE_BIN="${HOME_DIR}/ostium-webserver"
TS="$(date +%Y%m%d-%H%M%S)"
BACKUP="${HOME_DIR}/bak-deploy-${GIT_SHA}-${TS}"
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=8 -o ServerAliveInterval=5 -o ServerAliveCountMax=3 -o ConnectionAttempts=1"
REMOTE_TIMEOUT="${REMOTE_TIMEOUT:-20}"

# 每条远端命令都套 timeout：路由重启期间建立的 TCP 会"连上但不回包"，
# ConnectTimeout 只管握手，读阶段能静默挂死几分钟（实测挂 6 分钟没动静）。
remote() { timeout -k 5 "${REMOTE_TIMEOUT}" sshpass -e ssh ${SSH_OPTS} "root@${HOST}" "$@" </dev/null; }

# 远端单行输出：先收进变量再删 CR。不要写成 `remote ... | tr`——timeout 打死 sshpass 后
# 残留的 ssh 子进程仍握着管道，tr 等不到 EOF，整段会静默挂死（实测挂 5 分钟以上）。
rout() {
    local out
    out="$(remote "$1" 2>/dev/null)" || out=""
    out="${out//$'\r'/}"
    printf '%s' "${out}"
}

# 把本地脚本文件直接喂给远端 bash -s，绕开 PowerShell→wsl→ssh 三层的引号折叠
# （多加一层就要重写一遍转义，DT-611 那次留名单只认第一个值就出在这类多层拼接上）。
# 可选参数（如 check / prune）跟在 `bash -s` 后作为 $1 传给远端脚本。
rscript() {
    local f="$1"; shift || true
    timeout -k 5 "${REMOTE_TIMEOUT}" sshpass -e ssh ${SSH_OPTS} "root@${HOST}" "bash -s $*" < "$f"
}

# /api/version 只读一次（短超时）。它不是身份判据（sha256 才是），读不到就如实标注
# "unreadable"，不再多轮重连——重启后的建连抖动会让多轮重试把整条部署拖成十几分钟。

# 重启后按 3s 间隔重连轮询：重启会重置网络，第一次 ssh 必然被 reset。
wait_active() {
    local i
    for ((i = 1; i <= WAIT_TRIES; i++)); do
        if [[ "$(rout 'systemctl is-active ostium')" == "active" ]]; then
            [[ ${i} -gt 1 ]] && echo "[wait] 第 ${i} 次探测恢复（约 $(( (i - 1) * 3 ))s）"
            return 0
        fi
        sleep 3
    done
    return 1
}

# 重启后 ssh 通道往往比服务晚几秒恢复：读 sha256 要有界重试，别把"读不到"直接当成"不一致"
# （2026-12-09 实测：is-active 已 active，但随后一次 sha256sum 拿到空串，脚本据此误判并回滚，白滚一轮）。
read_remote_sha() {
    local i out
    for ((i = 1; i <= 6; i++)); do
        out="$(rout "sha256sum ${REMOTE_BIN} | cut -d' ' -f1")"
        [[ -n "${out}" ]] && { printf '%s' "${out}"; return 0; }
        sleep 3
    done
    return 1
}

# 回滚：正在运行的二进制不能被 cp 覆盖（ETXTBSY），必须 stop → cp → start → 等 active。
rollback() {
    local reason="$1" sha
    echo "[rollback] ${reason}；回滚到 ${BACKUP}" >&2
    remote "systemctl stop ostium" >/dev/null 2>&1 || true
    sleep 1
    remote "cp -a ${BACKUP} ${REMOTE_BIN} && chmod +x ${REMOTE_BIN}" >&2 \
        || { echo "[rollback] 复制回滚文件失败，需要人工介入" >&2; return 1; }
    remote "systemctl start ostium" >/dev/null 2>&1 || true
    wait_active || { echo "[rollback] 回滚后服务仍未起来，需要人工介入" >&2; return 1; }
    sha="$(read_remote_sha || true)"
    echo "[rollback] 已回滚，现役 sha256=${sha:0:16}…" >&2
    return 0
}

# 只读体检：不写远端任何文件，只读 ssh 通道 + 现役二进制 sha + /api/version。
# 静态页体检脚本（远端执行）：先算引用闭包，再判定"缺引用 / 孤儿"。
# 闭包三跳：index.html 的 src/href → CSS 里的 url(...)（字体）→ JS 里的 assets/ 字面路径
# （Vite 动态/静态导入的图片，不在 HTML/CSS 里出现）→ webmanifest 的 "src"（图标）。
# 首版只追一跳，把 3 个 woff2 和 icon-512.png 全报成孤儿（12 项里 11 项是假的）。
# 第二版漏了 JS：4 张 bg-*.webp 被当孤儿删掉，登录页品牌图全坏，靠手工 scp 回滚。
# 模式：check（只报）/ prune（删孤儿，删前逐个打印，再复查引用仍齐）。
static_audit_body() {
    cat <<'REMOTE_CHECK'
set -u
MODE="${1:-check}"
D=/root/.ostium/static
if [ ! -f "$D/index.html" ]; then echo "INDEX missing"; exit 0; fi
echo "INDEX_SHA $(sha256sum "$D/index.html" | cut -d' ' -f1)"
grep -oE '(src|href)="[^"]+"' "$D/index.html" | sed -E 's/^(src|href)="//; s/"$//' \
    | grep -vE '^(https?:)?//|^data:' | sed -E 's#^\./##; s#^/ui/##; s#^/##' | sort -u > /tmp/refs.txt
# `/api/docs`（后端自带的 Scalar 接口文档页）直接引 /scalar/standalone.js 与 /scalar/style.css，
# 这两个文件也在 static/ 里，但 index.html 不引用。只按 index.html 算闭包会把它们判成孤儿删掉，
# 文档页随即白屏（2026-12-30 实测：prune 删掉 2 个 scalar 文件，/ui/scalar/standalone.js 变成
# SPA 回退、返回 index.html 而状态码仍是 200，不查内容根本看不出来）。
# 所以把「后端自己吐的页面」也算成引用根；取不到时按下面的 scalar/ 豁免兜底。
if command -v curl >/dev/null 2>&1; then
    curl -sk --max-time 8 "https://127.0.0.1:${API_PORT:-443}/api/docs" 2>/dev/null \
        | grep -oE '(src|href)="/[^"]+"' | sed -E 's/^(src|href)="//; s/"$//' \
        | grep -vE '^//' | sed -E 's#^/##' >> /tmp/refs.txt
fi
sort -u /tmp/refs.txt -o /tmp/refs.txt
: > /tmp/refs2.txt
while IFS= read -r a; do
    dir="${a%/*}"; [ "$dir" = "$a" ] && dir="."
    case "$a" in
        *.css)
            [ -f "$D/$a" ] || continue
            grep -oE 'url\([^)]*\)' "$D/$a" 2>/dev/null \
                | sed -E "s/^url\((.*)\)$/\1/" | tr -d "\"'" \
                | sed -E 's#[?#][^)]*$##' | while IFS= read -r u; do
                    case "$u" in
                        ""|http*|//*|data:*) continue;;
                        ../*) printf '%s\n' "${dir%/*}/${u#../}";;
                        /*)   printf '%s\n' "${u#/}";;
                        *)    printf '%s\n' "${dir}/${u}";;
                    esac
                done ;;
        *.js|*.mjs)
            [ -f "$D/$a" ] || continue
            grep -oE 'assets/[A-Za-z0-9._-]+\.(webp|png|jpe?g|svg|gif|woff2?|ttf|otf|ico)' "$D/$a" 2>/dev/null \
                | sort -u | while IFS= read -r u; do printf '%s\n' "$u"; done ;;
        *.webmanifest|*.json)
            [ -f "$D/$a" ] || continue
            grep -oE '"src"\s*:\s*"[^"]+"' "$D/$a" 2>/dev/null \
                | sed -E 's/.*"([^"]+)"$/\1/' | while IFS= read -r u; do
                    case "$u" in
                        ""|http*|//*|data:*) continue;;
                        /*) printf '%s\n' "${u#/}";;
                        *)  printf '%s\n' "${dir}/${u}";;
                    esac
                done ;;
    esac
done < /tmp/refs.txt >> /tmp/refs2.txt
cat /tmp/refs2.txt >> /tmp/refs.txt
sort -u /tmp/refs.txt -o /tmp/refs.txt
rm -f /tmp/refs2.txt
while IFS= read -r a; do
    [ -n "$a" ] || continue
    if [ -f "$D/$a" ]; then echo "REF ok $a"; else echo "REF missing $a"; fi
done < /tmp/refs.txt
cd "$D" || exit 0
if [ "$MODE" = "prune" ]; then
    # 闭包为空说明 index.html 里没有本地引用（解析失败也走这条）：此时绝不能删，否则整目录清空。
    if [ ! -s /tmp/refs.txt ]; then echo "PRUNE abort：引用闭包为空"; exit 2; fi
    N=0
    while IFS= read -r f; do
        grep -qxF "$f" /tmp/refs.txt && continue
        case "$f" in index.html|sw.js|web-git.txt|scalar/*) continue;; esac
        rm -f -- "$f" && echo "PRUNE $f"; N=$((N+1))
    done < <(find . -type f | sed 's|^\./||' | sort)
    echo "PRUNED $N"
    MISS=0
    while IFS= read -r a; do
        [ -n "$a" ] || continue
        [ -f "$D/$a" ] || { echo "REF missing $a"; MISS=$((MISS+1)); }
    done < /tmp/refs.txt
    echo "PRUNE_MISSING $MISS"
    rm -f /tmp/refs.txt
    [ "$MISS" -eq 0 ] || exit 1
    exit 0
fi
find . -type f | sed 's|^\./||' | sort | while IFS= read -r f; do
    grep -qxF "$f" /tmp/refs.txt && continue
    case "$f" in index.html|sw.js|web-git.txt|scalar/*) continue;; esac
    echo "ORPHAN $f"
done
rm -f /tmp/refs.txt
REMOTE_CHECK
}

# web-only 的硬前提：这次复用的二进制必须与「上一条部署记录」逐位相同。
# 校验放在上传静态之前：宁可这一步失败退出，也不要把一份来历不明的二进制当成官方产物。
if [[ "${WEB_ONLY}" -eq 1 ]]; then
    export SSHPASS="${PASS}"
    LAST_REC="$(grep -F 'bin_sha256=' "${DEPLOY_LOG}" 2>/dev/null | tail -n 1)"
    LAST_BIN_SHA="$(printf '%s' "${LAST_REC}" | sed -n 's/.*bin_sha256=\([0-9a-f]\{64\}\).*/\1/p')"
    LIVE_SHA="$(read_remote_sha || true)"
    [[ -n "${LAST_BIN_SHA}" ]] || {
        echo "[web-only] 拒绝：${DEPLOY_LOG} 里读不到上一条 bin_sha256，没有可复用的官方产物" >&2
        echo "     先走一次全量发布（bash scripts/release_220.sh），让记录里有一份可对照的二进制" >&2
        exit 1
    }
    [[ -n "${LIVE_SHA}" ]] || { echo "[web-only] 拒绝：重试 6 次仍读不到远端现役二进制 sha256" >&2; exit 1; }
    if [[ "${LIVE_SHA}" != "${LAST_BIN_SHA}" ]]; then
        echo "[web-only] 拒绝：远端现役 sha256=${LIVE_SHA:0:16}… 与上一条部署记录 ${LAST_BIN_SHA:0:16}… 不同" >&2
        echo "     二进制在上次之后被换过（或记录与现场不符）；这条通道只复用上次那份产物，换二进制请走全量发布" >&2
        exit 1
    fi
    BIN_SHA="${LIVE_SHA}"
    BIN_BYTES="reuse"
    BACKUP="-"
    echo "[web-only] 复用现役二进制 sha256=${BIN_SHA:0:16}…（与 deploy-history 上一条一致）"
fi

# 用途：部署前确认"这条 sshpass 通道现在真的能用"，避免闸门过了、传输才炸。
if [[ "${CHECK_ONLY}" -eq 1 ]]; then
    export SSHPASS="${PASS}"
    LIVE_SHA="$(rout "sha256sum ${REMOTE_BIN} | cut -d' ' -f1")"
    echo "[check] 现役二进制 sha256=${LIVE_SHA:-<读不到>}"
    ACTIVE="$(rout "systemctl is-active ostium")"
    echo "[check] 服务状态=${ACTIVE:-<读不到>}"
    VJ="$(rout "curl -sk --max-time 5 https://127.0.0.1:${API_PORT}/api/version")"
    echo "[check] /api/version = ${VJ:-<读不到>}"
    [[ -n "${LIVE_SHA}" && "${ACTIVE}" == "active" ]] || { echo "[check] 通道或服务异常" >&2; exit 1; }
    echo "[check] 通道可用"

    # 静态页只读体检：index 引用是否有缺、有没有 index 根本不用的孤儿文件。
    # 孤儿不是错误，但会误导"删一个被引用资产"的反向实验（同名旧 bundle 仍在时 tar 覆盖后照样 200）。
    CTMP="$(mktemp -t checkXXXX.sh)"
    static_audit_body > "${CTMP}"
    CHK_OUT="$(rscript "${CTMP}" 2>/dev/null)"; CHK_OUT="${CHK_OUT//$'\r'/}"
    rm -f "${CTMP}"
    if [[ -n "${CHK_OUT}" ]]; then
        printf '%s\n' "${CHK_OUT}" | sed -E 's/^/[check] static /'
        MISSING="$(printf '%s\n' "${CHK_OUT}" | grep -c '^REF missing' || true)"
        ORPHAN="$(printf '%s\n' "${CHK_OUT}" | grep -c '^ORPHAN' || true)"
        echo "[check] 静态页：引用缺失 ${MISSING:-0} 项，孤儿文件 ${ORPHAN:-0} 项"
        [[ "${MISSING:-0}" -eq 0 ]] || { echo "[check] static 引用的资产有缺失，页面会坏" >&2; exit 1; }
    else
        echo "[check] 静态页体检读不到输出（跳过，不影响通道结论）"
    fi
    exit 0
fi

if [[ "${DRY_RUN}" -eq 1 ]]; then
    if [[ "${WEB_ONLY}" -eq 1 ]]; then
        echo "[plan] --web-only：只换静态，不传二进制、不重启"
        echo "  1) ssh ${HOST}: sha256sum ${REMOTE_BIN}，与 ${DEPLOY_LOG} 上一条 bin_sha256 比对（不等即退出）"
        echo "  2) sshpass scp -r ${WEB} → root@${HOST}:${HOME_DIR}/static"
        echo "  3) ssh ${HOST}: 写 static/web-git.txt（内容 ${GIT_SHA}）"
        echo "  4) 复核 /ui/index.html 的 sha 与本地一致、/api/version web_git=${GIT_SHA}、资产逐个 sha256 对齐"
        echo "  5) 按引用闭包删孤儿（web-git.txt 豁免），写 deploy-history.log 的 mode=web 记录"
        exit 0
    fi
    echo "[plan] 本地二进制 ${BIN:-<无>} sha256=${BIN_SHA:-?} bytes=${BIN_BYTES}"
    echo "[plan] （dry-run，不执行以下命令）"
    [[ -n "${BIN}" ]] && echo "  1) sshpass scp ${BIN} → root@${HOST}:${REMOTE_BIN}.new"
    echo "  2) ssh ${HOST}: cp -a ${REMOTE_BIN} ${BACKUP} 2>/dev/null; mv ${REMOTE_BIN}.new ${REMOTE_BIN}"
    echo "  3) ssh ${HOST}: systemctl restart ostium（随后 3s 间隔重连轮询 is-active，最多 ${WAIT_TRIES} 次）"
    echo "  4) ssh ${HOST}: sha256sum ${REMOTE_BIN}（期望 ${BIN_SHA:-?}）；不一致则 stop → cp 回 ${BACKUP} → start → 轮询"
    if [[ "${GIT_EXPLICIT:-0}" -eq 1 ]]; then
        echo "  5) ssh ${HOST}: curl -sk https://127.0.0.1:${API_PORT}/api/version（显式 --git：git 字段必须含 ${GIT_SHA}）"
    else
        echo "  5) ssh ${HOST}: curl -sk https://127.0.0.1:${API_PORT}/api/version（git 字段只作溯源，不同仅告警；身份以 sha256 认定）"
    fi
    [[ -n "${WEB}" ]] && echo "  6) sshpass scp -r ${WEB} → root@${HOST}:${HOME_DIR}/static"
    [[ "${PRUNE_STATIC}" -eq 1 ]] && echo "  7) ssh ${HOST}: 按引用闭包删 static 里的孤儿（逐个打印，删后复查引用仍齐；失败则回滚 static）"
    echo "  8) ssh ${HOST}: 部署后自检静态页（引用缺失/孤儿计数，写入 deploy-history.log 的 static_check 字段）"
    [[ "${ROLLBACK_TEST}" -eq 1 ]] && echo "  9) 核对通过后按 --rollback-test 主动回滚一次（退出码 3）"
    exit 0
fi

export SSHPASS="${PASS}"
# 发布前现场前提（R-2d04028a）：carrier 测试历史不得随部署上线。完整部署随后会重启
# ostium（空历史生效）；--web-only 不重启，必须已有空历史文件。两种路径都在上传前拒绝脏历史。
LINK_HISTORY_MODE="restart"
[[ "${WEB_ONLY}" -eq 1 ]] && LINK_HISTORY_MODE="no-restart"
bash "${ROOT}/scripts/check_link_diag_history.sh" --host "${HOST}" --password "${PASS}" --mode "${LINK_HISTORY_MODE}" || {
    echo "[deploy] 拒绝部署：carrier 测试历史未清空；先按上面的命令清理并重启 ostium" >&2
    exit 1
}
VERIFY_API="bin-reused"
if [[ "${WEB_ONLY}" -eq 0 ]]; then
echo "[deploy] 上传二进制 ${BIN_BYTES} B → ${HOST}:${REMOTE_BIN}"
timeout 180 sshpass -e scp ${SSH_OPTS} "${BIN}" "root@${HOST}:${REMOTE_BIN}.new" || { echo "[deploy] scp 失败" >&2; exit 1; }

echo "[deploy] 备份旧二进制到 ${BACKUP} 并替换"
remote "set -e; cp -a ${REMOTE_BIN} ${BACKUP} 2>/dev/null || true; mv ${REMOTE_BIN}.new ${REMOTE_BIN}; chmod +x ${REMOTE_BIN}" \
    || { echo "[deploy] 替换失败（旧文件已备份：${BACKUP}）" >&2; exit 1; }

echo "[deploy] 重启服务（重启会重置网络，ssh 必然掉一次，改为 3s 间隔重连轮询最多 ${WAIT_TRIES} 次）"
remote "systemctl restart ostium" >/dev/null 2>&1 || true
wait_active || { rollback "重启后 ${WAIT_TRIES} 次探测都没等到 active"; exit 1; }

RUNNING_SHA="$(read_remote_sha)" || {
    echo "[verify] 重试 6 次（3s 间隔）仍读不到远端 sha256；不判定为一致，按失败回滚" >&2
    rollback "读不到远端 sha256"; exit 1
}
echo "[verify] 远端 sha256=${RUNNING_SHA:0:16}… 本地=${BIN_SHA:0:16}…"
if [[ "${RUNNING_SHA}" != "${BIN_SHA}" ]]; then
    rollback "远端 sha256 与本地不一致"; exit 1
fi

VERIFY_API="unreadable"
# TLS 监听刚起时先给 5s 静默期；仍读不到再补一次，两次都不行才记 unreadable。
sleep 5
VERSION_JSON="$(rout "curl -sk --max-time 5 https://127.0.0.1:${API_PORT}/api/version")"
[[ -n "${VERSION_JSON}" ]] || { sleep 5; VERSION_JSON="$(rout "curl -sk --max-time 5 https://127.0.0.1:${API_PORT}/api/version")"; }
if [[ -n "${VERSION_JSON}" ]]; then
    REMOTE_GIT="$(printf '%s' "${VERSION_JSON}" | sed -n 's/.*"git":"\([^"]*\)".*/\1/p')"
    echo "[verify] /api/version git=${REMOTE_GIT:-?} version=$(printf '%s' "${VERSION_JSON}" | sed -n 's/.*"version":"\([^"]*\)".*/\1/p')"
    if [[ -z "${REMOTE_GIT}" ]]; then
        VERIFY_API="no-git-field"
        echo "[verify] /api/version 里没有 git 字段，只靠 sha256 认定身份" >&2
    elif [[ "${REMOTE_GIT}" == "unknown" ]]; then
        VERIFY_API="unknown"
        echo "[verify] 二进制自报 git=unknown（构建时未注入 LANDSCAPE_GIT_SHA），只靠 sha256 认定身份" >&2
    elif [[ "${REMOTE_GIT}" != "${GIT_SHA}"* ]]; then
        # 二进制身份由 sha256 认定；git 字段是"由哪个提交构建"的溯源信息。
        # 部署预编译产物时 HEAD 早已前进，两者不同是正常的；只有调用方显式 --git 声称"就是这个提交"才算不一致。
        if [[ "${GIT_EXPLICIT:-0}" -eq 1 ]]; then
            rollback "二进制自报 git=${REMOTE_GIT}、显式 --git 要求 ${GIT_SHA}"; exit 1
        fi
        VERIFY_API="git-differs"
        echo "[verify] 二进制由 git=${REMOTE_GIT} 构建，当前 HEAD=${GIT_SHA}；sha256 已一致，按预编译产物接受" >&2
    else
        VERIFY_API="ok"
    fi
else
    echo "[verify] 读不到 /api/version（ssh 传输或端口未 ready），只靠 sha256 认定身份" >&2
fi
fi  # end of (WEB_ONLY -eq 0) 的二进制段

if [[ "${ROLLBACK_TEST}" -eq 1 && "${WEB_ONLY}" -eq 0 ]]; then
    echo "[rollback-test] 部署已确认成功，改用真回滚路径把 ${BACKUP} 换回（验证 stop→cp→start 这一段）" >&2
    rollback "按 --rollback-test 主动触发"
    echo "[rollback-test] 回滚路径验证完成；现役已回到旧版，需重新执行一次部署换回新版" >&2
    exit 3
fi

WEB_SHA="-"
if [[ -n "${WEB}" ]]; then
    echo "[deploy] 上传前端 ${WEB}"
    TMP_TGZ="$(mktemp -t webXXXX.tgz)"
    ( cd "${WEB}" && tar -czf "${TMP_TGZ}" . ) || exit 1
    timeout 180 sshpass -e scp ${SSH_OPTS} "${TMP_TGZ}" "root@${HOST}:/tmp/ostium-web.tgz" || exit 1
    remote "set -e; rm -rf ${HOME_DIR}/static.prev; cp -a ${HOME_DIR}/static ${HOME_DIR}/static.prev 2>/dev/null || true; \
        rm -rf ${HOME_DIR}/static && mkdir -p ${HOME_DIR}/static && \
            tar -xzf /tmp/ostium-web.tgz -C ${HOME_DIR}/static && rm -f /tmp/ostium-web.tgz" || exit 1
    # 静态页自己带一份提交号：/api/version 的 git 是"二进制由哪个提交构建"，
    # web-only 换版后二进制没变、静态变了，两个号会不一样；不写这一份，界面与取证就分不清前后端版本。
    remote "printf '%s\n' '${GIT_SHA}' > ${HOME_DIR}/static/web-git.txt" || exit 1
    WEB_SHA="$(sha256sum "${WEB}/index.html" | cut -d' ' -f1)"
    # 旧写法是拿 /api/version 的 web_index_sha256 比对——那个字段由服务端对"当前 static/index.html"
    # 现算（version.rs:63 index_sha256(&ctx.web_root.join("index.html"))），等于拿刚写进去的文件跟自己比，
    # 恒等、守卫是空的（2026-12-09 实测：往 index.html 末行塞一句注释，旧写法照样判"通过"）。
    # 现在只认真实可观测的两件事：① 线上 /ui/index.html 的字节 sha == 本地；② 页面引用的资产逐个 200。
    SERVED_SHA="$(rout "curl -sk --max-time 8 https://127.0.0.1:${API_PORT}/ui/index.html | sha256sum | cut -d' ' -f1")"
    echo "[verify] web index 本地=${WEB_SHA:0:16}… 线上=${SERVED_SHA:0:16}…"
    if [[ "${SERVED_SHA}" != "${WEB_SHA}" ]]; then
        echo "[verify] 线上 /ui/index.html 与本地不一致（或读不到），回滚 static" >&2
        remote "rm -rf ${HOME_DIR}/static && mv ${HOME_DIR}/static.prev ${HOME_DIR}/static" >&2
        exit 1
    fi
    ASSETS="$(grep -oE '(src|href)="[^"]+"' "${WEB}/index.html" \
        | sed -E 's/^(src|href)="//; s/"$//' \
        | grep -vE '^(https?:)?//|^data:' \
        | sed -E 's#^\./##; s#^/ui/##; s#^/##' | sort -u)"
    BAD_ASSET=""
    # 资产不能用 HTTP 判：服务端对 /ui/<未知路径> 会回 SPA 兜底页（200 + index.html），
    # 于是"删掉 js 仍全 200"（2026-12-09 实测踩到）。改为比磁盘字节：逐个 sha256 对齐。
    for asset in ${ASSETS}; do
        lsha="$(sha256sum "${WEB}/${asset}" 2>/dev/null | cut -d' ' -f1)"
        rsha="$(rout "sha256sum ${HOME_DIR}/static/${asset} 2>/dev/null | cut -d' ' -f1")"
        if [[ -z "${lsha}" || -z "${rsha}" || "${rsha}" != "${lsha}" ]]; then
            BAD_ASSET="${asset}（本地 ${lsha:0:8}… 线上 ${rsha:0:8}…）"; break
        fi
    done
    if [[ -n "${BAD_ASSET}" ]]; then
        echo "[verify] 页面引用的资产不完整或不一致：${BAD_ASSET}，回滚 static" >&2
        remote "rm -rf ${HOME_DIR}/static && mv ${HOME_DIR}/static.prev ${HOME_DIR}/static" >&2
        exit 1
    fi
    echo "[verify] web 资产自检通过（$(printf '%s\n' ${ASSETS} | wc -l) 个引用逐个 sha256 对齐）"
    # 静态页自报的提交号也要被服务端读出来：否则"换了静态但界面还报旧号"没人发现。
    # 后端未升级（没有 web_git 字段）时只比 index sha，并在日志里明说降级。
    WEB_GIT_LIVE="$(rout "curl -sk --max-time 8 https://127.0.0.1:${API_PORT}/api/version" \
        | sed -n 's/.*"web_git":"\([^"]*\)".*/\1/p')"
    if [[ -n "${WEB_GIT_LIVE}" ]]; then
        if [[ "${WEB_GIT_LIVE}" != "${GIT_SHA}"* ]]; then
            echo "[verify] /api/version web_git=${WEB_GIT_LIVE}、期望 ${GIT_SHA}：服务端读到的静态页提交不是这份，回滚 static" >&2
            remote "rm -rf ${HOME_DIR}/static && mv ${HOME_DIR}/static.prev ${HOME_DIR}/static" >&2
            exit 1
        fi
        echo "[verify] /api/version web_git=${WEB_GIT_LIVE}（静态页提交一致）"
    else
        echo "[verify] /api/version 没有 web_git 字段（后端未升级），本次只比 index sha" >&2
    fi
    if [[ "${PRUNE_STATIC}" -eq 1 ]]; then
        # 静态目录是"每次 tar 整包覆盖"，历史 bundle 会一次次堆进去（220 现已堆过 8 个无人引用的 css）。
        # 这里按同一套闭包删孤儿：只删闭包外的文件，index.html / sw.js 永不删；删后复查引用仍齐，
        # 不齐就整目录回滚到 static.prev。
        PTMP="$(mktemp -t pruneXXXX.sh)"
        static_audit_body > "${PTMP}"
        PRUNE_BEFORE="$(rout "du -sk ${HOME_DIR}/static | cut -f1")"
        PRUNE_OUT="$(rscript "${PTMP}" prune 2>/dev/null)"; PRUNE_RC=$?
        PRUNE_OUT="${PRUNE_OUT//$'\r'/}"
        rm -f "${PTMP}"
        printf '%s\n' "${PRUNE_OUT}" | grep -E '^(PRUNE|REF missing|PRUNE abort)' | sed -E 's/^/[prune] /' || true
        PRUNED="$(printf '%s\n' "${PRUNE_OUT}" | sed -n 's/^PRUNED //p')"
        PRUNE_MISS="$(printf '%s\n' "${PRUNE_OUT}" | sed -n 's/^PRUNE_MISSING //p')"
        PRUNE_AFTER="$(rout "du -sk ${HOME_DIR}/static | cut -f1")"
        echo "[prune] 删除 ${PRUNED:-?} 个孤儿，目录 ${PRUNE_BEFORE:-?}K → ${PRUNE_AFTER:-?}K，剩余引用缺失 ${PRUNE_MISS:-?}"
        if [[ "${PRUNE_RC}" -ne 0 || "${PRUNE_MISS:-1}" != "0" ]]; then
            echo "[prune] 失败（rc=${PRUNE_RC} missing=${PRUNE_MISS:-?}），回滚 static" >&2
            remote "rm -rf ${HOME_DIR}/static && mv ${HOME_DIR}/static.prev ${HOME_DIR}/static" >&2
            exit 1
        fi
    fi
    remote "rm -rf ${HOME_DIR}/static.prev" >/dev/null 2>&1
    rm -f "${TMP_TGZ}"
fi

# 备份是无界增长的：冒烟几轮就堆出 16 份 × 61M（220 根分区 72%）。收敛规则：
# 与现役同 sha 的只留最近 2 份；sha 不同的（真旧版回滚点）最多留 2 份（至少 1 份不做清理）。
# 备份是文件不是目录。收尾把留下来的清单打出来，并在「一份异版都没有」时明说——
# 那种情况下换版失败只能重建，不能假装有回滚点（DT-611 的教训）。
rotate_backups() {
    local out alt_count
    out="$(remote "set -u; same=0; alt=0; for f in \$(ls -1t ${HOME_DIR}/bak-deploy-* 2>/dev/null); do \
            s=\$(sha256sum \"\$f\" | cut -d' ' -f1); \
            if [ \"\$s\" = \"${BIN_SHA}\" ]; then same=\$((same+1)); \
                if [ \$same -gt 2 ]; then rm -f \"\$f\"; fi; \
            else alt=\$((alt+1)); \
                if [ \$alt -gt 2 ]; then rm -f \"\$f\"; fi; \
            fi; done; echo KEPT; for f in \$(ls -1t ${HOME_DIR}/bak-deploy-* 2>/dev/null); do \
            s=\$(sha256sum \"\$f\" | cut -d' ' -f1 | cut -c1-9); echo \" \$f \$s\"; done")"
    out="${out//$'\r'/}"
    # 解析远端清单：远端每行是 " <绝对路径> <sha9>"。不要用带前导空格的 grep 模式匹配
    # （路径前缀是 /root/...，" bak-deploy-" 那个前导空格根本对不上，会静默解析出 0 份）；
    # 这里先用 sed 裁掉路径前缀，再用 bash 字段比较，避免模式与文本脱节。
    local lines line p s kept_n alt_count
    lines="$(printf '%s\n' "${out}" | sed -n 's#.*/bak-deploy-#bak-deploy-#p')"
    kept_n=0; alt_count=0
    while IFS= read -r line; do
        [[ -n "${line}" ]] || continue
        s="${line##* }"
        p="${line% *}"
        kept_n=$((kept_n + 1))
        [[ "${s}" == "${BIN_SHA:0:9}" ]] || alt_count=$((alt_count + 1))
        printf '  - %s (sha %s)\n' "${p}" "${s}"
    done <<< "${lines}"
    echo "[rotate] 备份保留 ${kept_n} 份（同版≤2 + 异版≤2）"
    if [[ "${kept_n}" -eq 0 ]]; then
        echo "[rotate] 注意：一份备份都没留下（回滚点缺失）；换版失败只能按提交号重建"
    elif [[ "${alt_count}" -eq 0 ]]; then
        echo "[rotate] 注意：没有异版回滚点（留下的都是现役同版 ${BIN_SHA:0:9}）；换版失败只能按提交号重建"
    fi
}

# 部署后自检：把「线上静态页是否自洽」变成每次部署都留痕的一行事实，
# 不再靠人事后想起来跑 --check-only。只读，不删不改；引用缺失才算失败（孤儿只报数）。
STATIC_CHECK="skip"
STATIC_BAD=0

SCTMP="$(mktemp -t selfcheckXXXX.sh)"
static_audit_body > "${SCTMP}"
SC_OUT="$(rscript "${SCTMP}" check 2>/dev/null)"
rm -f "${SCTMP}"
classify_static_output "${SC_OUT}" || true

mkdir -p "$(dirname "${DEPLOY_LOG}")"
# mode=bin：换过二进制（整链发布）；mode=web：只换静态、二进制按上一条记录的 sha 复用。
# web_git 是静态页自报的提交号（`<web_root>/web-git.txt`），与 bin 的 git 分开记，
# 这样"前端换到哪一版、后端还停在哪一版"是同一条记录里两列事实，不用猜。
MODE="bin"; [[ "${WEB_ONLY}" -eq 1 ]] && MODE="web"
printf 'time=%s host=%s mode=%s git=%s web_git=%s bin_bytes=%s bin_sha256=%s web_index_sha256=%s api_verify=%s static_check=%s backup=%s %s\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${HOST}" "${MODE}" "${GIT_SHA}" "${GIT_SHA}" "${BIN_BYTES}" "${BIN_SHA}" "${WEB_SHA}" "${VERIFY_API}" "${STATIC_CHECK}" "${BACKUP}" "${CI_LINE}" \
    >> "${DEPLOY_LOG}"

if [[ "${WEB_ONLY}" -eq 1 ]]; then
    echo "[done] 静态换版完成：线上 /ui/index.html 与本地一致（index sha=${WEB_SHA:0:12}…），二进制未动（sha256=${BIN_SHA:0:12}…）"
elif [[ "${VERIFY_API}" == "ok" ]]; then
    echo "[done] 部署完成：远端 sha256 一致、/api/version git=${GIT_SHA} 一致；回滚点 ${BACKUP}"
else
    echo "[done] 部署完成（仅 sha256 核对，/api/version=${VERIFY_API}）：远端 sha256=${BIN_SHA:0:12}…；回滚点 ${BACKUP}"
fi
# web-only 压根没换二进制，备份轮转不需要跑（跑了也只是把同 sha 的备份数收敛到 2 份）。
[[ "${WEB_ONLY}" -eq 0 ]] && rotate_backups
echo "[done] 部署记录：${DEPLOY_LOG}"
[[ "${STATIC_BAD}" -eq 0 ]] || { echo "[done] 部署本身成功，但静态页自检不过（static_check=${STATIC_CHECK}）" >&2; exit 1; }
exit 0
