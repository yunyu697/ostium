#!/usr/bin/env bash
# 纯前端热替换：只换 220 的 `static/`，**不重启** landscape。
#
# 为什么单独立一条入口：`deploy_220.sh` 的重启是为加载新二进制准备的，而它是路由器本体，
# `systemctl restart` 会重置接口、SSH 必掉线一次。只改前端却走整条 release 链，等于白断一次网。
# 依据：`landscape-webserver/src/main.rs` 用 `ServeDir::new(config.web.web_root).fallback(...)`，
# tower-http 的 ServeDir 每个请求现读磁盘，所以换文件立即生效，进程不用动（台账 DP-115）。
#
# 用法（在 WSL 里跑）：
#   bash scripts/web_hotswap.sh --web ~/landscape-build/landscape-webui/dist
#   bash scripts/web_hotswap.sh --web <dist> --check-only      # 只读体检，不上传
#   bash scripts/web_hotswap.sh --web <dist> --keep-orphans    # 不删旧 bundle
#   可选：--host 10.0.0.220（默认）、--password 123456（默认）、--dry-run
#
# 判据（缺一条就 rc=1）：
#   1. 线上 `/ui/index.html` 字节 sha == 本地 index.html
#   2. index.html 与各 css 里的引用逐个 200（含 3 份 woff2）
#   3. 引用缺失 0；孤儿按引用闭包具名删除后仍 0
#   4. `/api/version.started_at` 前后相同 —— 不同就说明中途重启过（本脚本不该发生）
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="10.0.0.220"
PASS="123456"
WEB=""
CHECK_ONLY=0
DRY_RUN=0
PRUNE_STATIC=1
HOME_DIR="/root/.landscape-router"
REMOTE_TIMEOUT="${REMOTE_TIMEOUT:-60}"
UI_PORT="${UI_PORT:-443}"
LOG="${ROOT}/target/web-hotswap.log"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --web) WEB="${2:-}"; shift 2 ;;
        --host) HOST="${2:-}"; shift 2 ;;
        --password) PASS="${2:-}"; shift 2 ;;
        --check-only) CHECK_ONLY=1; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        --keep-orphans) PRUNE_STATIC=0; shift ;;
        -h|--help) sed -n '/^#!/d; /^#/p' "$0"; exit 0 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

if [[ -z "${WEB}" ]]; then
    echo "[hotswap] 必须给 --web <dist 目录>" >&2
    exit 2
fi
if [[ ! -f "${WEB}/index.html" ]]; then
    echo "[hotswap] ${WEB} 里没有 index.html，不是构建产物" >&2
    exit 2
fi

export SSHPASS="${PASS}"
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=8"

remote() { timeout -k 5 "${REMOTE_TIMEOUT}" sshpass -e ssh ${SSH_OPTS} "root@${HOST}" "$@" </dev/null; }

# 远端单行输出：先收进变量再删 CR（直接管道给 tr 会在 timeout 打死 sshpass 后挂死，见 DT-6xx）
rout() {
    local out
    out="$(remote "$1" 2>/dev/null)" || out=""
    out="${out//$'\r'/}"
    printf '%s' "${out}"
}

# 本地脚本文件喂远端 bash -s，可选参数跟在后面作为 $1..（绕开多层引号折叠）
rscript() {
    local f="$1"; shift || true
    timeout -k 5 "${REMOTE_TIMEOUT}" sshpass -e ssh ${SSH_OPTS} "root@${HOST}" "bash -s $*" < "$f"
}

# ---------- 远端体检/清理脚本（LF，走 rscript） ----------
CHK="$(mktemp -t hotswapXXXX.sh)"
cat > "${CHK}" <<'REMOTE'
set -u
MODE="${1:-check}"
D="${2:-/root/.landscape-router/static}"
U="${3:-https://127.0.0.1:443}"

refs() {
    grep -h -oE '(src|href)="/[^"]+"' "$D/index.html" | cut -d'"' -f2
    grep -h -oE 'url\([^)]*\)' "$D"/assets/*.css 2>/dev/null | sed 's/.*url(//; s/)$//; s/["'"'"']//g'
    # JS 里 import 成 URL 的资源（品牌背景图等）不出现在 index/css，漏扫会被当孤儿删掉
    grep -h -oE '/assets/[A-Za-z0-9._-]+' "$D"/assets/*.js 2>/dev/null
    # manifest 里的图标只在运行时读，index.html 看不到；少这一跳会把 icon-512 当孤儿删掉
    grep -h -oE '"src"[[:space:]]*:[[:space:]]*"/[^"]+"' "$D/manifest.webmanifest" 2>/dev/null \
        | sed 's/.*:[[:space:]]*"//; s/"$//'
}
# 永不删：index 兜底页、service worker（代码里 register，不在 index.html 里引用）
PROTECT="sw.js index.html"
# 把 "/assets/x.css" 这种根相对路径映射到磁盘
map() { printf '%s\n' "$1" | sed 's#^/#/#' | sed "s#^/#$D/#"; }

report() {
    local miss=0 orph=0 ref u f
    local reflist
    reflist="$(refs | sort -u)"
    while IFS= read -r u; do
        [[ -z "$u" ]] && continue
        f="$(map "$u")"
        if [[ -f "$f" ]]; then
            echo "REF ok $u"
        else
            echo "REF missing $u"
            miss=$((miss + 1))
        fi
    done <<< "$reflist"
    for f in "$D"/assets/*; do
        [[ -e "$f" ]] || continue
        u="/assets/$(basename "$f")"
        case " ${PROTECT} " in *" $(basename "$f") "*) continue ;; esac
        if ! printf '%s\n' "$reflist" | grep -qxF "$u"; then
            echo "ORPHAN $u"
            orph=$((orph + 1))
        fi
    done
    echo "SUMMARY missing=$miss orphan=$orph"
}

if [[ "$MODE" == "prune" ]]; then
    reflist="$(refs | sort -u)"
    for f in "$D"/assets/*; do
        [[ -e "$f" ]] || continue
        u="/assets/$(basename "$f")"
        case " ${PROTECT} " in *" $(basename "$f") "*) continue ;; esac
        if ! printf '%s\n' "$reflist" | grep -qxF "$u"; then
            rm -f -- "$f" && echo "PRUNED $u"
        fi
    done
    report
elif [[ "$MODE" == "report" ]]; then
    report
elif [[ "$MODE" == "sha" ]]; then
    sha256sum "$D/index.html" | cut -d' ' -f1
elif [[ "$MODE" == "served" ]]; then
    curl -k -s "$U/ui/index.html" | sha256sum | cut -d' ' -f1
elif [[ "$MODE" == "assets" ]]; then
    refs | sort -u | while IFS= read -r u; do
        [[ -z "$u" ]] && continue
        code="$(curl -k -s -o /dev/null -w '%{http_code}' "$U$u")"
        echo "HTTP $code $u"
    done
elif [[ "$MODE" == "extract" ]]; then
    tar -xzf /tmp/landscape-web.tgz -C "$D" && rm -f /tmp/landscape-web.tgz && echo EXTRACT ok
fi
REMOTE

check_and_clean() {
    local out missing orphan
    out="$(rscript "${CHK}" report 2>&1)" || true
    out="${out//$'\r'/}"
    missing="$(printf '%s\n' "${out}" | sed -n 's/^SUMMARY missing=\([0-9]*\) orphan=\([0-9]*\)/\1/p')"
    orphan="$(printf '%s\n' "${out}" | sed -n 's/^SUMMARY missing=\([0-9]*\) orphan=\([0-9]*\)/\2/p')"
    if [[ -z "${missing}" ]]; then
        echo "[hotswap] 体检读不到 SUMMARY，静态页状态未知" >&2
        printf '%s\n' "${out}" | grep -E '^REF missing|^REF ok' | head -20
        return 1
    fi
    echo "[hotswap] 静态页：引用缺失 ${missing} 项 / 孤儿 ${orphan} 项"
    if [[ "${missing}" -ne 0 ]]; then
        printf '%s\n' "${out}" | grep '^REF missing'
        return 1
    fi
    if [[ "${orphan}" -ne 0 && "${PRUNE_STATIC}" -eq 1 ]]; then
        out="$(rscript "${CHK}" prune 2>&1)" || true
        out="${out//$'\r'/}"
        printf '%s\n' "${out}" | grep '^PRUNED' | sed 's/^/[hotswap] /'
        orphan="$(printf '%s\n' "${out}" | sed -n 's/^SUMMARY missing=\([0-9]*\) orphan=\([0-9]*\)/\2/p')"
        missing="$(printf '%s\n' "${out}" | sed -n 's/^SUMMARY missing=\([0-9]*\) orphan=\([0-9]*\)/\1/p')"
        if [[ "${missing:-1}" -ne 0 || "${orphan:-1}" -ne 0 ]]; then
            echo "[hotswap] 清理后仍不干净（missing=${missing:-?} orphan=${orphan:-?}）" >&2
            return 1
        fi
        echo "[hotswap] 清理后：引用缺失 0 / 孤儿 0"
    fi
    return 0
}

INDEX_SHA="$(sha256sum "${WEB}/index.html" | cut -d' ' -f1)"
echo "[hotswap] 本地 index.html ${INDEX_SHA:0:16}…（$(wc -c < "${WEB}/index.html" | tr -d ' ') B）"

STARTED_BEFORE="$(rout "curl -k -s https://127.0.0.1:${UI_PORT}/api/version" | sed -n 's/.*"started_at":\([0-9]*\).*/\1/p')"
echo "[hotswap] 换前 started_at=${STARTED_BEFORE:-unreadable}"

if [[ "${CHECK_ONLY}" -eq 1 ]]; then
    check_and_clean || exit 1
    echo "[hotswap] --check-only 结束，未上传"
    exit 0
fi

if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "[hotswap] --dry-run：将 tar → scp → 远端解包到 ${HOME_DIR}/static，再校验 sha/引用/started_at"
    exit 0
fi

echo "[hotswap] 打包"
TGZ="$(mktemp -t webXXXX.tgz)"
tar czf "${TGZ}" -C "${WEB}" .

echo "[hotswap] 上传"
timeout 180 sshpass -e scp ${SSH_OPTS} "${TGZ}" "root@${HOST}:/tmp/landscape-web.tgz" || { echo "[hotswap] scp 失败" >&2; exit 1; }
rm -f "${TGZ}"

echo "[hotswap] 远端解包（不重启）"
EXTRACT_OUT="$(rscript "${CHK}" extract 2>&1)" || true
printf '%s\n' "${EXTRACT_OUT//$'\r'/}" | grep -qxF 'EXTRACT ok' || { echo "[hotswap] 解包失败" >&2; exit 1; }
DISK_SHA="$(rscript "${CHK}" sha 2>/dev/null | tr -d '\r' | tail -1)"
echo "[hotswap] 磁盘 index.html ${DISK_SHA:0:16}…"
if [[ "${DISK_SHA}" != "${INDEX_SHA}" ]]; then
    echo "[hotswap] 磁盘 sha 与本地不一致" >&2
    exit 1
fi

SERVED_SHA="$(rscript "${CHK}" served "${HOME_DIR}/static" "https://127.0.0.1:${UI_PORT}" 2>/dev/null | tr -d '\r' | tail -1)"
echo "[hotswap] 线上 index.html ${SERVED_SHA:0:16}…"
if [[ "${SERVED_SHA}" != "${INDEX_SHA}" ]]; then
    echo "[hotswap] 线上 sha 与本地不一致（ServeDir 没读到新文件？）" >&2
    exit 1
fi

echo "[hotswap] 引用逐个取状态码"
ASSETS_OUT="$(rscript "${CHK}" assets "${HOME_DIR}/static" "https://127.0.0.1:${UI_PORT}" 2>&1)" || true
ASSETS_OUT="${ASSETS_OUT//$'\r'/}"
BAD="$(printf '%s\n' "${ASSETS_OUT}" | grep '^HTTP ' | grep -vc '^HTTP 200 ' || true)"
printf '%s\n' "${ASSETS_OUT}" | grep '^HTTP ' | sed 's/^/[hotswap] /'
if [[ "${BAD:-1}" -ne 0 ]]; then
    echo "[hotswap] 有 ${BAD} 个引用不是 200" >&2
    exit 1
fi

check_and_clean || exit 1

STARTED_AFTER="$(rout "curl -k -s https://127.0.0.1:${UI_PORT}/api/version" | sed -n 's/.*"started_at":\([0-9]*\).*/\1/p')"
echo "[hotswap] 换后 started_at=${STARTED_AFTER:-unreadable}"
if [[ -z "${STARTED_BEFORE}" || -z "${STARTED_AFTER}" ]]; then
    echo "[hotswap] started_at 读不到，无法证明没重启（静态页本身已就位）" >&2
    exit 1
fi
if [[ "${STARTED_BEFORE}" != "${STARTED_AFTER}" ]]; then
    echo "[hotswap] started_at 变了（${STARTED_BEFORE} → ${STARTED_AFTER}）= 中途重启过" >&2
    exit 1
fi

mkdir -p "$(dirname "${LOG}")"
printf 'time=%s host=%s index_sha256=%s started_at=%s restart=no rc=0\n' \
    "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${HOST}" "${INDEX_SHA}" "${STARTED_AFTER}" >> "${LOG}"
echo "[hotswap] 完成：static 已换、未重启（started_at=${STARTED_AFTER}），记录写入 ${LOG}"
