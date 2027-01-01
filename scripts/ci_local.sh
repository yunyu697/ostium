#!/usr/bin/env bash
#
# 本地跑一遍 .github/workflows/check.yml 的门禁（CI 的对等替代）。
#
# 为什么需要它：fork yunyu697/landscape 的 Actions 被 GitHub 按"fork 用量规模"
# 策略整仓禁用（`gh workflow run` 直接回 422 "Actions has been disabled for this
# repository"），push 不再生成 run。开发机上的门禁脚本原本散在 C:\temp，不在仓库里，
# 换机就丢；这里把六个 job 的可跑部分收敛成一条命令，没装工具的门禁显式记 SKIP，
# 绝不静默当绿。
#
# 用法（在仓库根，WSL/Linux）：
#   bash scripts/ci_local.sh                 # 全跑，缺工具的记为 UNCOVERED
#   bash scripts/ci_local.sh --only clippy   # 只跑匹配到的门禁
#   bash scripts/ci_local.sh --only check,clippy,fmt   # 逗号分隔跑多项
#   bash scripts/ci_local.sh --changed       # 只跑 origin/main..HEAD 改动面相关的门禁
#   bash scripts/ci_local.sh --changed <ref> # 相对指定 ref（自动取 merge-base）
#   bash scripts/ci_local.sh --range A..B    # 显式区间（pre-push 钩子用它）
#   bash scripts/ci_local.sh --changed --plan # 只打印改动面会选哪些门禁，不执行
#   bash scripts/ci_local.sh --strict        # 未覆盖（SKIP）或未跑（少跑）都算失败
#   bash scripts/ci_local.sh --web           # 只改前端页面的批次：跑页面判据集并盖 web 章（full=0 web=1）
#                                            # 默认集 = frontend,frontend-types,frontend-tests,frame,docs,scripts
#                                            # 章只对静态换版有效；二进制必须原封不动复用（部署侧校验）
#
# 对照 check.yml 的六个 job：
#   rust-check            → deps / check / clippy / clippy-matrix
#   rust-format-check     → fmt
#   rust-unit-tests       → test-apps / test-webserver
#   config-cli-e2e        → test-core / e2e  （该 job 先跑 common、database 的 lib 测试）
#   c-format-check        → cformat   （自带 pinned clang-format，无需系统安装）
#   frontend-format-check → frontend  （pnpm 装在 ~/opt/node/bin 时会自动补 PATH，缺则 SKIP）
#
# 仓库自有门禁：
#   docs-progress         → docs      （PROGRESS.html 必须与 PROGRESS.md 同步，只看 md 指纹）
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}" || exit 1

# 盖章用：搬去无空格副本前先记住原仓库路径与提交号（副本里没有 .git，事后算不出来）。
ORIG_ROOT="${CI_LOCAL_ORIG_ROOT:-${ROOT}}"
ORIG_SHA="${CI_LOCAL_ORIG_SHA:-$(git -C "${ROOT}" rev-parse HEAD 2>/dev/null || echo unknown)}"
export CI_LOCAL_ORIG_ROOT="${ORIG_ROOT}" CI_LOCAL_ORIG_SHA="${ORIG_SHA}"

# 门禁只跑一遍就算数，增量缓存纯属浪费：`target/debug/incremental` 曾涨到 67G，
# 把 WSL 磁盘顶到 102G（见 AGENTS §11）。增量关掉后 debug 产物只留在 deps 里。
export CARGO_INCREMENTAL=0

ONLY=""
STRICT=0
NOSYNC=0
RANGE=""
CHREF=""
PLAN=0
# --web：只改前端页面的批次走这一类章（full=0 web=1），部署侧只认它做「静态换版」，
# 二进制必须原封不动复用上一份；判据是部署侧比对现役 sha256 与上一条部署记录一致。
# 为什么要有：全量 18 项 + Rust release 构建一条链 20 分钟出头，页面批次根本没动 Rust，
# 却每轮都重编整份二进制（实测 12 条链 章→部署 中位 16.7 分钟，全是这一步）。
WEB_ONLY=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --only) ONLY="${2:-}"; shift 2 ;;
        --web) WEB_ONLY=1; shift ;;
        --strict) STRICT=1; shift ;;
        --plan) PLAN=1; shift ;;
        --no-sync) NOSYNC=1; shift ;;
        --range) RANGE="${2:-}"; shift 2 ;;
        --changed)
            if [[ $# -ge 2 && "${2}" != -* ]]; then
                CHREF="$2"; shift 2
            else
                CHREF="origin/main"; shift
            fi
            ;;
        -h|--help) sed -n '2,28p' "$0"; exit 0 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

if [[ -n "${ONLY}" && ( -n "${RANGE}" || -n "${CHREF}" ) ]]; then
    echo "不要同时给 --only 和 --changed/--range（一个是手选、一个是按改动面选）" >&2
    exit 2
fi

# --web 的默认门禁集：页面批次能影响到的全部判据。显式给了 --only 就尊重调用方（但仍不许跳过前端三件）。
# docs（PROGRESS 渲染同步）也在里面：页面批次通常会顺手改 PROGRESS/CHANGELOG，渲染不同步属于同一批的错。
if [[ "${WEB_ONLY}" -eq 1 && -z "${ONLY}" ]]; then
    # scripts 也在里面：它几秒钟就跑完（bash -n + 契约脚本的 --self-test + 部署门禁拒绝路径），
    # 而发布链本身就在 scripts/ 下——页面批次顺手改了 release/deploy 脚本同样要被抓。
    ONLY="frontend,frontend-types,frontend-tests,frame,docs,scripts,narrow-layout"
fi

# 改动面 → 门禁的映射只写在这里；pre-push 钩子不再自带一份规则（两处规则会各自跑偏）。
gates_for_range() {
    local range="$1" f out="" want_rust=0 want_c=0 want_fe=0 want_scripts=0 want_docs=0
    while IFS= read -r f; do
        case "${f}" in
            # 这五个文件里有「可空语义」判据表（scripts/check_nullable_docs.py），
            # 后端文档注释掉了必须有人发现，所以它们同时算 scripts 面的改动。
            landscape-webserver/src/system/wan_failover.rs|landscape-webserver/src/system/wan_quality.rs|landscape-webserver/src/system/safe_mode.rs|landscape-webserver/src/system/capture.rs|landscape-common/src/dns/status.rs)
                want_rust=1; want_scripts=1 ;;
            landscape-ebpf/src/bpf/*) [[ "${f}" == *vmlinux.h ]] && continue; want_c=1 ;;
            *.rs|Cargo.toml|Cargo.lock|rust-toolchain*) want_rust=1 ;;
            landscape-webui/*) want_fe=1 ;;
            scripts/*.sh|scripts/*.py) want_scripts=1 ;;
            TODO.md|docs/design/PROGRESS.md|docs/design/PROGRESS.html) want_docs=1 ;;
        esac
    done < <(git diff --name-only "${range}" 2>/dev/null)
    if [[ "${want_rust}" -eq 1 ]]; then out="check,clippy,fmt,test-core,test-apps,test-webserver"; fi
    if [[ "${want_docs}" -eq 1 ]]; then out="${out:+${out},}docs"; fi
    if [[ "${want_c}" -eq 1 ]]; then out="${out:+${out},}cformat"; fi
    if [[ "${want_fe}" -eq 1 ]]; then out="${out:+${out},}frontend,frontend-types,frontend-tests"; fi
    if [[ "${want_scripts}" -eq 1 ]]; then out="${out:+${out},}scripts"; fi
    printf '%s' "${out}"
}

if [[ -n "${RANGE}" || -n "${CHREF}" ]]; then
    if [[ -z "${RANGE}" ]]; then
        BASE_REF="$(git merge-base "${CHREF}" HEAD 2>/dev/null || echo "${CHREF}")"
        RANGE="${BASE_REF}..HEAD"
    fi
    SEL="$(gates_for_range "${RANGE}")"
    if [[ -z "${SEL}" ]]; then
        echo "改动面 ${RANGE} 为空或只在文档/脚本，没有需要跑的门禁"
        exit 0
    fi
    echo "改动面 ${RANGE} → 门禁: ${SEL}"
    if [[ "${PLAN}" -eq 1 ]]; then exit 0; fi
    ONLY="${SEL}"
fi

# 路径带空格时先在 WSL 原生副本上重跑一遍本脚本（DT-568 同族：仓库在 Windows 的
# `/mnt/c/Users/Tyler Zhang/...` 下，libbpf-sys 的 Makefile 会把首行拆成
# `make: *** No rule to make target '%.c', needed by '/mnt/c/Users/Tyler'.`）。
# 改动面已经在原仓库算完，只把 --only/--strict 带过去（副本里没有 .git）。
if [[ "${ROOT}" == *" "* && "${NOSYNC}" -eq 0 ]]; then
    TREE="${CI_LOCAL_TREE:-${HOME}/landscape-build}"
    echo "仓库路径含空格，先同步源码到 ${TREE} 再跑（target/ 与 .git 不同步）"
    # node_modules / dist / .cache 不参与门禁（前端格式检查本来就要 pnpm，缺则 SKIP），
    # 但它们有几十万个小文件，走 9p 同步会把一次门禁拖到十几分钟。
    # 同步实现统一在 wsl_sync_lib.sh：裸 tar 会保留源 mtime，cargo 可能据此跳过重建。
    # shellcheck source=scripts/wsl_sync_lib.sh
    source "${ROOT}/scripts/wsl_sync_lib.sh"
    wsl_sync_tree "${ROOT}" "${TREE}" gate || { echo "同步源码失败" >&2; exit 1; }
    RELOC=(--no-sync)
    [[ -n "${ONLY}" ]] && RELOC+=(--only "${ONLY}")
    [[ "${STRICT}" -eq 1 ]] && RELOC+=(--strict)
    # --web（前端章）必须一起带过去：漏掉它副本里就按「全量」判，六个判据跑完也只落一条
    # 「未跑: 11 项」的结论、盖不出 web 章，`release_220.sh --web-only` 只能读上一枚旧全量章。
    [[ "${WEB_ONLY}" -eq 1 ]] && RELOC+=(--web)
    # 副本里没有 .git，静态闸要查 wave-N tag 时得回到原仓库读。
    export OSTIUM_REPO_ROOT="${ROOT}"
    cd "${TREE}" || exit 1
    exec bash "${TREE}/scripts/ci_local.sh" "${RELOC[@]}"
fi

# --only 支持逗号分隔的多项（pre-push 钩子按改动面挑门禁，一次跑完）。
# 必须整名字匹配：子串匹配会让 `--only clippy` 顺带跑 `clippy-matrix`（实测过）。
want() {
    local name="$1" item
    [[ -z "${ONLY}" ]] && return 0
    local IFS=','
    for item in ${ONLY}; do
        [[ "${name}" == "${item}" ]] && return 0
    done
    return 1
}


LOG="${CI_LOCAL_LOG:-${ROOT}/target/ci-local.log}"
mkdir -p "$(dirname "${LOG}")"
: > "${LOG}"

if [[ -f "${HOME}/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    . "${HOME}/.cargo/env"
fi

FAILED=0
UNCOVERED=0
NOTRUN=""
SUMMARY=""
RAN=0
RAN_NAMES=''

now() { date +%s; }

mark() { SUMMARY="${SUMMARY}$1"$'\n'; }

# run_gate <名字> <命令...>；缺工具用 skip_gate
run_gate() {
    local name="$1"; shift
    if ! want "${name}"; then NOTRUN="${NOTRUN} ${name}"; return 0; fi
    local start end rc
    start=$(now)
    {
        echo
        echo "### ${name}"
        echo "\$ $*"
    } >> "${LOG}"
    if "$@" >> "${LOG}" 2>&1; then
        end=$(now)
        RAN=$((RAN + 1))
        RAN_NAMES="${RAN_NAMES} ${name}"
        printf 'PASS  %-16s %3ss\n' "${name}" $((end - start))
        mark "$(printf 'PASS|%s|%ss' "${name}" $((end - start)))"
    else
        rc=$?
        end=$(now)
        printf 'FAIL  %-16s %3ss  (rc=%s)\n' "${name}" $((end - start)) "${rc}"
        awk -v pat="### ${name}" 'index($0, pat){f=1} f' "${LOG}" | tail -n 40
        mark "$(printf 'FAIL|%s|%ss' "${name}" $((end - start)))"
        FAILED=1
    fi
}

skip_gate() {
    local name="$1" reason="$2"
    if ! want "${name}"; then NOTRUN="${NOTRUN} ${name}"; return 0; fi
    printf 'SKIP  %-16s %s\n' "${name}" "${reason}"
    mark "$(printf 'SKIP|%s|%s' "${name}" "${reason}")"
    UNCOVERED=1
}

# ---------- rust-check ----------
deps_sqlite() {
    local features out
    for features in metric-persistent metric-persistent,gateway; do
        out="$(cargo tree --locked -p landscape-webserver --no-default-features \
            --features "${features}" --edges normal --prefix none)" || return 1
        if grep -E '^(sqlx-(mysql|postgres)|sea-orm-cli) v' <<< "${out}"; then
            echo "发布依赖里出现了数据库驱动/迁移 CLI（features=${features}）" >&2
            return 1
        fi
    done
}
clippy_matrix() {
    cargo clippy --locked -p landscape-metric --no-default-features -- -D warnings && \
    cargo clippy --locked -p landscape-webserver --no-default-features -- -D warnings && \
    cargo clippy --locked -p landscape-common --features mem-track -- -D warnings && \
    cargo clippy --locked -p landscape-common --features openapi -- -D warnings && \
    cargo clippy --locked -p landscape-database -p migration --all-targets \
        --features landscape-database/postgres-driver,landscape-database/mysql-driver,migration/cli -- -D warnings
}
# ---------- rust-unit-tests ----------
test_apps() { cargo test --locked -p landscape-apps --lib; }
test_webserver() { cargo test --locked -p landscape-webserver; }
# ---------- config-cli-e2e ----------
# CI 这个 job 先跑 landscape-common 与 landscape-database 的 lib 测试，再跑 CLI 端到端。
# 前半段原来在本地没有对等门禁（只有 test-apps / test-webserver 两支），交叉验证时补上。
test_core() {
    cargo test --locked -p landscape-common --lib && \
    cargo test --locked -p landscape-database --lib
}
# ---------- 路由引擎单测 ----------
# 门禁此前只跑 apps / webserver / common / database 四个 crate，`landscape-core`
# 一行没跑——而默认路由、LAN 路由、v6 前缀放宽全在它里面。后果不是理论上的：
# `parse_if_inet6` 把 `/proc/net/if_inet6` 的 ifindex 当成了前缀长度（/128 主机被
# 放宽成 /ifindex），配套单测的夹具地址又少拼两个 0，两处一起红着，没人发现。
# 2026-12-22 修掉并补上这支门禁。
test_core_engine() { cargo test --locked -p landscape-core --lib; }
# ---------- 主程序单测 ----------
# `landscape` 这个 crate 是 daemon 本体（571 条单测：接口归属、证书兜底、netlink 解析……），
# 却一直没有任何门禁跑它——产品改名 landscape→ostium 时证书兜底单测的域名手抄件
# 没跟着改，红到今天没人知道。NEEDS_NIC 类测试统一 `#[ignore]`，不靠环境碰运气。
test_daemon() { cargo test --locked -p landscape --lib; }
# ---------- 剩余包的 lib 测试 ----------
# 门禁矩阵此前只跑 apps / webserver / common / database / core / daemon 六个包，
# workspace 里还有 7 个含测试的包一支门禁都没跑——单测写得再多也只是本地跑过。
# 本门禁覆盖其中 5 个非特权可跑的：gateway、metric、macro、migration、protobuf。
# 另两个要特权的包（landscape-dns 需 CAP_NET_ADMIN 设 SO_MARK、landscape-ebpf 需
# CAP_BPF 建 map）暂不在门禁矩阵内，缺口由 scripts/check_rule_static.py 打印出来，
# 见 rules-gates.tsv 的 R-47cf9817。
test_rest() {
    cargo test --locked \
        -p landscape-gateway -p landscape-metric -p landscape-macro -p migration \
        -p landscape-protobuf
}
# DNS 过滤跳与 scope/mark 路由键单测：只跑 resolve::filter_upstream 与 server::builder，
# 不触碰需要 CAP_NET_ADMIN 的 SO_MARK 用例。
test_dns_filter() {
    cargo test --locked -p landscape-dns --lib resolve::filter_upstream && \
    cargo test --locked -p landscape-dns --lib server::builder
}
e2e() {
    cargo build --locked -p landscape-webserver && \
    bash scripts/config_cli_test.sh target/debug/landscape-webserver
}
# ---------- frontend-format-check ----------
# CI 是两步：先 pnpm install --frozen-lockfile，再按 workspace 过滤跑 format:check。
# 这里合成一个门禁，冷树也能一次跑过；warm 时 install 只做锁文件校验，几秒。
frontend() {
    pnpm install --frozen-lockfile && \
    pnpm --filter landscape-webui run format:check
}
# ---------- frontend-types / frontend-tests ----------
# 格式检查只保「排版一致」：类型错、单测红照样能推 main。这两项 2026-12-10 之前
# 只在隔离副本里手工跑，等于没有门禁。install 在每个 gate 里再跑一次是 warm 的
# 锁文件校验（几百毫秒），换来 `--only frontend-types` 单独跑也能自洽。
fe_install() { pnpm install --frozen-lockfile >/dev/null; }
frontend_types() { fe_install && pnpm --filter landscape-webui exec vue-tsc --noEmit; }
frontend_tests() { fe_install && pnpm --filter landscape-webui run test; }
# ---------- shell-scripts ----------
# scripts/*.sh 此前没有任何静态检查：`set -u` 下拼错变量名（web_hotswap.sh 的
# `${orph}`）只能靠人肉撞见。bash -n 查语法、shellcheck -S warning 查真实缺陷。
scripts_check() {
    bash scripts/check_scripts.sh || return 1
    # 部署门禁的拒绝路径自测：桩掉 sshpass、在临时目录造章与部署记录，证明六条拒绝真的会拦。
    bash scripts/test_deploy_guards.sh || return 1
    # 失败提示只说一次：全站不许本地 errorText、不许重复弹窗（N69）。
    bash scripts/check_error_toast.sh --self-test >/dev/null || return 1
    bash scripts/check_error_toast.sh || return 1
    envelope_check
    extractor_check
    # 网络平面写入口 → 安全模式 commit-confirm 盘点表（R2-F5）：新增写入口不得静默。
    python3 scripts/check_network_write_guard.py --self-test || return 1
    python3 scripts/check_network_write_guard.py || return 1
    # 可空语义：§2.1 那批字段必须带字段级文档（utoipa 会带进 OpenAPI），删一行就红。
    python3 scripts/check_nullable_docs.py --self-test >/dev/null || return 1
    python3 scripts/check_nullable_docs.py || return 1
    interceptor_check
    # 规则→闸对照表：AGENTS.md 每条硬句都要入表，标了「有闸/部分」的闸必须真实存在且被接上。
    # --self-test 先跑：test:<crate>:<测试函数> 令牌的解析器自己要先证明会红。
    python3 scripts/rule_gates.py --self-test || return 1
    python3 scripts/rule_gates.py || return 1
    # 硬句「静」类静态闸：钩子安装入口与 hooksPath、测试门禁矩阵覆盖每个含测试的包、
    # 发布链接线、旧克隆 target。同一批闸在 .github/workflows/check.yml 的 rule-gates job
    # 里也跑（本机 pre-push 跑不到别人 PR，只有 CI 才算唯一入口）。
    python3 scripts/check_rule_static.py --self-test >/dev/null || return 1
    python3 scripts/check_rule_static.py || return 1
    # 前端硬句闸：间距 4 网格、圆角五档、字号档位、卡片不被裁、.pg-page 不被压、
    # 表格行高、图标唯一来源。存量债走 scripts/ui-rules-baseline.tsv 棘轮。
    python3 scripts/check_ui_rules.py --self-test >/dev/null || return 1
    python3 scripts/check_ui_rules.py || return 1
}

# ---------- frontend api interceptors ----------
# `axios.create(...)` 起私有实例不过 `applyInterceptors` ＝ 不带 Authorization、不接
# 401 跳登录、不接 X-Refresh-Token：页面整页 401（auth.missing_header），而单测与类型
# 检查全绿（26.8.14 的 wifi-guest-ap 接口层）。判据同样自带 --self-test。
interceptor_check() {
    python3 scripts/check_api_interceptors.py --self-test &&
        python3 scripts/check_api_interceptors.py
}

# ---------- backend extractors ----------
# axum 的 `Path<T>` / `Query<T>` 解析失败走框架默认响应：纯文本 + 内部措辞，既不带
# `error_id`，也把 `Cannot parse value at index 1` 这种原文透给客户端。统一用
# `ApiPath` / `ApiQuery`（26.8.12 / 26.8.13），并用判据挡住新增。
extractor_check() {
    python3 scripts/check_extractors.py --self-test &&
        python3 scripts/check_extractors.py
}

# ---------- frontend envelope ----------
# 接口层直返 axios 响应 = 漏解后端的 `{ data }` 信封，界面分支静默永不渲染；
# 单测喂已解包对象、页面又不报错，缺陷能活很久（26.8.6 resource、26.8.10 dangling）。
# 检查器自带 --self-test：注入已知违规必须判红，避免判据自己失效还报绿。
envelope_check() {
    python3 scripts/check_envelope.py --self-test &&
        python3 scripts/check_envelope.py
}

# ---------- docs-progress ----------
# PROGRESS.md 改了但没重渲染 PROGRESS.html，是「人不在本机 / 没有 Markdown 查看器时
# 打开全是裸表格」的直接原因。生成器只读 md，--check 只比源指纹，几百毫秒。
docs_progress() { python3 scripts/render_progress.py --check; }

# ---------- docs-todo ----------
# TODO.md 表头的「待办 N·进行中 n·…」长期手抄：一行被切成 5 列、两行被并成一行、
# 状态文字黏进上一格，都会让某一整条待办从计数里消失而不报错（R3-F9 实测只数到 124/145）。
# 所以先查结构（每行列数 == 本表表头列数），再由结构出数，最后拿数核表头；self-test 是回放已知故障。
docs_todo() {
    python3 scripts/todo_count.py --self-test &&
        python3 scripts/todo_count.py --check
}

docs_all() { docs_progress && docs_todo; }

# ---------- frame-metrics ----------
# screens.html 是唯一视觉基线；令牌值靠人手抄进 v0-metrics.css 时，帧改一次就静默漂一次
# （N47 表头内距、行高 118/64 两次争议都是这么来的）。dump 出 json（要 playwright），
# lint 纯 node 比 json ↔ 令牌，能在没有浏览器的环境里也跑。
frame_metrics() { node landscape-webui/scripts/frame-metrics.mjs; }

# ---------- narrow-layout ----------
# AGENTS.md §8.5「窄窗口不得出现横向滚动、按钮被裁切、图标与文字错位」只能靠渲染后量：
# 这台机开真浏览器量侧栏（1100 折叠轨道 + 760/390 抽屉的两种视图），要 @playwright/test 与一台活着的 Ostium
# （默认 220，可用 OSTIUM_BASE 换）；缺任一样由调用块显式 SKIP，不静默当绿。判据与阈值写在脚本头注释里。
narrow_layout() { node landscape-webui/e2e/narrow-layout.mjs; }

if command -v cargo >/dev/null 2>&1; then
    run_gate deps        deps_sqlite
    run_gate check       cargo check --locked --workspace --features metric-persistent
    run_gate clippy      cargo clippy --locked --workspace --all-targets --features metric-persistent -- -D warnings
    run_gate clippy-matrix clippy_matrix
    run_gate fmt         cargo fmt -- --check
    run_gate test-core   test_core
    run_gate test-core-engine test_core_engine
    run_gate test-daemon test_daemon
    run_gate test-apps   test_apps
    run_gate test-webserver test_webserver
    run_gate test-rest   test_rest
    run_gate test-dns-filter test_dns_filter
    run_gate e2e         e2e
else
    for name in deps check clippy clippy-matrix fmt test-core test-core-engine test-daemon test-apps test-webserver test-rest test-dns-filter e2e; do
        skip_gate "${name}" "没有 cargo（.cargo/env 未加载）"
    done
fi

run_gate cformat bash scripts/check_c_format.sh

# node/pnpm：装在用户目录时要补 PATH——`wsl bash -c` 不走 .bashrc，否则
# 「明明装了 pnpm」仍落 SKIP（DT-569）。两处都没有时自动装（无 root、幂等，
# 见 WT-112）；不想让它下载就 CI_LOCAL_AUTO_NODE=0。
ensure_pnpm() {
    [[ -x "${HOME}/opt/node/bin/node" ]] && export PATH="${HOME}/opt/node/bin:${PATH}"
    if command -v node >/dev/null 2>&1 && command -v pnpm >/dev/null 2>&1; then
        return 0
    fi
    [[ "${CI_LOCAL_AUTO_NODE:-1}" == "1" ]] || return 1
    [[ -f scripts/setup_node_pnpm.sh ]] || return 1
    echo "没找到 node/pnpm，自动执行 scripts/setup_node_pnpm.sh（WT-112）"
    bash scripts/setup_node_pnpm.sh >>"${LOG}" 2>&1 || return 1
    [[ -x "${HOME}/opt/node/bin/node" ]] && export PATH="${HOME}/opt/node/bin:${PATH}"
    command -v pnpm >/dev/null 2>&1
}

if ensure_pnpm; then
    run_gate frontend frontend
    run_gate frontend-types frontend_types
    run_gate frontend-tests frontend_tests
else
    for name in frontend frontend-types frontend-tests; do
        skip_gate "${name}" "没有 pnpm / node，自动安装也没成（详见日志；CI_LOCAL_AUTO_NODE=0 可禁用自动安装）"
    done
fi

# 脚本静态检查 + 接口信封检查：shellcheck 或 python3 不在就显式 SKIP
# （--strict 下算失败），不静默当绿。
if command -v shellcheck >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
    run_gate scripts scripts_check
else
    skip_gate scripts "缺 shellcheck 或 python3（脚本静态检查 + 接口信封检查都要用）"
fi

# 进度页渲染同步 + TODO 表头机核：python3 缺失就显式 SKIP（--strict 下算失败），不静默当绿。
if command -v python3 >/dev/null 2>&1; then
    run_gate docs docs_all
else
    skip_gate docs "没有 python3（无法校验 PROGRESS.html 与 md 同步、无法核对 TODO 表头数字）"
fi

# 唯一视觉基线闸：令牌值必须等于 screens.html 帧值（纯 node，不跑浏览器）。
if command -v node >/dev/null 2>&1; then
    run_gate frame frame_metrics
else
    skip_gate frame "没有 node（无法校验令牌与 screens.html 帧值一致）"
fi

# 窄窗口侧栏真机量测（R-42ced2d9）：脚本自起 vite dev 量仓库当前源码、220 只当数据源（/api 代理）。
# 要 node + pnpm + landscape-webui 里装了 @playwright/test 与 chromium + Ostium 可达（OSTIUM_BASE，默认 220:8443）。
# 缺任一样显式 SKIP（--strict 下算失败），不静默当绿。
NARROW_BASE="${OSTIUM_BASE:-https://10.0.0.220:8443}"
if command -v node >/dev/null 2>&1 && command -v pnpm >/dev/null 2>&1 \
    && (cd landscape-webui && node -e "require.resolve('@playwright/test')" >/dev/null 2>&1) \
    && curl -sk -m 3 -o /dev/null "${NARROW_BASE}/"; then
    run_gate narrow-layout narrow_layout
else
    skip_gate narrow-layout "缺 node/pnpm/@playwright/test 或 Ostium（${NARROW_BASE}）不可达，窄窗口侧栏真机量测跑不了"
fi

echo
echo "---- 汇总 ----"
echo "${SUMMARY}"
echo "日志: ${LOG}"

# 全量全绿才盖章：deploy_remote.py 只认这枚章，用来挡住「改了没跑门禁就上机」。
# 章落在原仓库的 target/ 下（副本跑完也要写回原仓库），内容是 sha + 门禁数 + 时间。
stamp_pass() {
    local dir="${ORIG_ROOT}/target"
    mkdir -p "${dir}" || return 0
    # gates 的项数以这里为准（部署侧只按下界挡「少跑的章」，不再复制一份常数）。
    printf 'result=pass\nfull=1\nweb=0\nsha=%s\ngates=18\ntime=%s\n' \
        "${ORIG_SHA}" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "${dir}/ci-local-stamp"
    echo "盖章: ${dir}/ci-local-stamp（sha=${ORIG_SHA:0:9}, 18 项全绿）"
}

# --web 的章：只证明「这套前端在该提交上过了页面相关判据」，不含 Rust 侧。
# 故意写成另一种章（full=0 web=1）而不是复用全量章：部署侧据此判断
# 「这次只换静态、二进制必须原封不动」，两类章在磁盘上不可互认。
stamp_web() {
    local dir="${ORIG_ROOT}/target"
    mkdir -p "${dir}" || return 0
    printf 'result=pass\nfull=0\nweb=1\nsha=%s\ngates=%s\ntime=%s\n' \
        "${ORIG_SHA}" "${RAN}" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "${dir}/ci-local-stamp"
    echo "盖章(web): ${dir}/ci-local-stamp（sha=${ORIG_SHA:0:9}, ${RAN} 项前端判据全绿，不含 Rust）"
}

if [[ "${FAILED}" -ne 0 ]]; then
    echo "结论: 有门禁失败"
    exit 1
fi
if [[ "${WEB_ONLY}" -eq 1 ]]; then
    # 前端章：选中的每一项都必须真跑完（没 SKIP、没漏跑），且至少 4 项——否则章等于空章。
    # 判据只比"选中集"内的项，不能直接拿全量 NOTRUN：全量里另外 11 项本来就不该跑，
    # 用它们判断会让 --web 永远盖不出章（2026-12-30 首次实跑撞到）。
    WEB_MISSING=""
    IFS=','
    for tok in ${ONLY}; do
        [[ " ${RAN_NAMES} " == *" ${tok} "* ]] || WEB_MISSING="${WEB_MISSING} ${tok}"
    done
    if [[ "${UNCOVERED}" -ne 0 || -n "${WEB_MISSING}" || "${RAN}" -lt 4 ]]; then
        echo "结论: --web：有前端判据未覆盖或未跑（SKIP:${UNCOVERED} 未跑:${local_missing:-无} 实跑:${RAN}），不盖章" >&2
        exit 1
    fi
    stamp_web
    exit 0
fi
if [[ "${STRICT}" -eq 1 && ( "${UNCOVERED}" -ne 0 || -n "${NOTRUN}" ) ]]; then
    echo "结论: --strict：有门禁未覆盖或未跑（SKIP:${UNCOVERED} 未跑:${NOTRUN:-无}）"
    exit 1
fi
if [[ "${UNCOVERED}" -ne 0 ]]; then
    echo "结论: 已跑门禁全绿；未覆盖项见 SKIP（不算绿）"
elif [[ -n "${NOTRUN}" ]]; then
    echo "结论: 已跑门禁全绿；未跑:${NOTRUN}（按改动面/--only 少跑，不等于全绿）"
else
    echo "结论: 六个 job 全部覆盖且全绿"
    stamp_pass
fi
