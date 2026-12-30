#!/usr/bin/env bash
# deploy_220.sh 的门禁拒绝路径自测：不连 220、不碰线上，只在临时目录里造状态喂给同一个脚本。
#
# 为什么要这个：web-only 通道（页面批次只换静态、复用现役二进制）新增了三条硬前提
# ——① 必须有章 ② 必须是 web 章且实跑 ≥4 项、提交号对得上 ③ 现役二进制 sha 必须等于
# 部署记录上一条。这些判断散在两百行脚本里，靠读代码无法证明它们真的会拦；
# 一旦哪条被改坏，坏结果是把一份来历不明的二进制当成官方产物推上机，而日志看起来"部署成功"。
# 所以用桩 sshpass 把远端读数变成固定值，让每条拒绝路径都能复现出退出码与原因。
#
# 用法：bash scripts/test_deploy_guards.sh            # 全过退出 0
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="${HERE}/deploy_220.sh"
[[ -f "${SRC}" ]] || { echo "找不到 ${SRC}" >&2; exit 2; }

TMP="$(mktemp -d -t deployguardsXXXX)"
cleanup() { rm -rf "${TMP}"; }
trap cleanup EXIT

PASS_N=0
FAIL_N=0
ok()   { echo "  ✓ $1"; PASS_N=$((PASS_N + 1)); }
bad()  { echo "  ✗ $1" >&2; FAIL_N=$((FAIL_N + 1)); }

SHA_OK="$(printf 'a%.0s' {1..64})"
SHA_OTHER="$(printf 'b%.0s' {1..64})"
GIT="0123456789abcdef"

# ---------- 桩：PATH 里放一个假 sshpass ----------
# deploy 的所有远端动作都走 `sshpass -e ssh|scp ...`，把 sshpass 换成读环境变量回话的脚本，
# 整条链路就变成"远端读数由测试决定"，不需要真机。
STUB="${TMP}/bin"
mkdir -p "${STUB}"
cat > "${STUB}/sshpass" <<'STUBEOF'
#!/usr/bin/env bash
shift   # 丢掉 -e / -p <pass>
tool="$1"; shift
if [[ "${tool}" == "scp" ]]; then exit 0; fi
cmd="$*"
# 远端 `sha256sum … | cut -d' ' -f1` 的最终输出就是裸 sha：桩不能把文件名带回来，
# 否则 deploy 侧拿到的是"sha + 路径"，会误判成"与记录不同"。
case "${cmd}" in
    *sha256sum*)  printf '%s\n' "${STUB_LIVE_SHA:-}"; exit 0 ;;
    *is-active*)  printf 'active\n'; exit 0 ;;
    *"/api/version"*) printf '{"version":"0","git":"unknown","web_git":null}\n'; exit 0 ;;
    *) exit 0 ;;
esac
STUBEOF
chmod +x "${STUB}/sshpass"

# ---------- 每个用例一个干净的 fixture ----------
# 布局必须是 `<root>/scripts/deploy_220.sh`：脚本用 BASH_SOURCE/.. 推 ROOT，章和部署记录都在 ROOT/target 下。
mkfixture() {
    local d="${TMP}/$1"
    mkdir -p "${d}/scripts" "${d}/target" "${d}/web"
    cp "${SRC}" "${d}/scripts/deploy_220.sh"
    printf '<html>ok</html>\n' > "${d}/web/index.html"
    printf 'time=2026-12-30T00:00:00Z host=10.0.0.220 mode=bin git=%s web_git=%s bin_bytes=1 bin_sha256=%s web_index_sha256=%s api_verify=ok static_check=ok backup=- ci=pass\n' \
        "${GIT}" "${GIT}" "${SHA_OK}" "${SHA_OK}" > "${d}/target/deploy-history.log"
    printf '%s' "${d}"
}

stamp() {   # stamp <dir> <result> <full> <web> <gates> <sha>
    printf 'result=%s\nfull=%s\nweb=%s\nsha=%s\ngates=%s\ntime=2026-12-30T00:00:00Z\n' \
        "$2" "$3" "$4" "$6" "$5" > "$1/target/ci-local-stamp"
}

# 桩回报的"现役二进制 sha"，由每个用例在跑之前设好（全局，别用 `VAR=… run` 前缀：
# bash 里给函数调用加前缀赋值的变量不会导出给函数里的子进程，桩会读到空值而误判）。
STUB_LIVE_SHA=""

# run <dir> <expect-exit> <expect-text> [extra args…]
run() {
    local d="$1" want="$2" text="$3"; shift 3
    local out rc
    out="$(cd "${d}" && PATH="${STUB}:${PATH}" STUB_LIVE_SHA="${STUB_LIVE_SHA}" \
        bash scripts/deploy_220.sh --host 10.9.9.9 --password x --git "${GIT}" \
        --web "${d}/web" "$@" 2>&1)"
    rc=$?
    if [[ "${rc}" -ne "${want}" ]]; then
        bad "$(printf '%s：期望退出 %s、实际 %s' "${d##*/}" "${want}" "${rc}")"
        printf '%s\n' "${out}" | tail -4 | sed 's/^/      /' >&2
        return 1
    fi
    if ! printf '%s' "${out}" | grep -qF "${text}"; then
        bad "$(printf '%s：输出里没有「%s」' "${d##*/}" "${text}")"
        printf '%s\n' "${out}" | tail -4 | sed 's/^/      /' >&2
        return 1
    fi
    ok "${d##*/}"
}

echo "[guard] ① 没有章 → 拒绝"
d="$(mkfixture g1)"
run "${d}" 1 "没有门禁章"

echo "[guard] ② 全量章拿来做 web-only → 拒绝"
d="$(mkfixture g2)"
stamp "${d}" pass 1 0 17 "${GIT}"
run "${d}" 1 "需要 web 章" --web-only

echo "[guard] ③ web 章只跑 3 项 → 拒绝（空章）"
d="$(mkfixture g3)"
stamp "${d}" pass 0 1 3 "${GIT}"
run "${d}" 1 "少于 4 项" --web-only

echo "[guard] ④ web 章提交号不是 HEAD → 拒绝"
d="$(mkfixture g4)"
stamp "${d}" pass 0 1 5 "deadbeef00"
run "${d}" 1 "静态页不是这份过闸的前端" --web-only

echo "[guard] ⑤ 现役二进制与部署记录不同 → 拒绝"
d="$(mkfixture g5)"
stamp "${d}" pass 0 1 5 "${GIT}"
STUB_LIVE_SHA="${SHA_OTHER}"; run "${d}" 1 "与上一条部署记录" --web-only

echo "[guard] ⑥ 部署记录里读不到 bin_sha256 → 拒绝"
d="$(mkfixture g6)"
stamp "${d}" pass 0 1 5 "${GIT}"
printf 'time=x host=y mode=web git=%s web_git=%s bin_sha256= web_index_sha256=\n' "${GIT}" "${GIT}" > "${d}/target/deploy-history.log"
STUB_LIVE_SHA="${SHA_OK}"; run "${d}" 1 "读不到上一条 bin_sha256" --web-only

echo "[guard] ⑦ 章与现役二进制都成立 → 放行（dry-run 只打计划）"
d="$(mkfixture g7)"
stamp "${d}" pass 0 1 5 "${GIT}"
STUB_LIVE_SHA="${SHA_OK}"; run "${d}" 0 "复用现役二进制" --web-only --dry-run

echo
if [[ "${FAIL_N}" -eq 0 ]]; then
    echo "[guard] 全部通过：${PASS_N} 条拒绝/放行路径符合预期"
    exit 0
fi
echo "[guard] 失败 ${FAIL_N} 条（通过 ${PASS_N} 条）" >&2
exit 1
