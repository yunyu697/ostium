#!/usr/bin/env bash
# 把 Windows 侧工作区同步到 WSL 原生构建副本。
#
# 为什么不用 tar：tar 保留源文件 mtime，而 cargo 的 freshness 只看 mtime。
# Windows 侧编辑产生的 mtime 可能早于副本里上一次的编译产物（跨文件系统换算、
# 时钟粒度都会造成），于是「内容变了但 mtime 更旧」→ cargo 认定没变 → 门禁绿灯、
# 发布出去的是旧代码。G3 实测过一次：新加的单测根本没被编进测试二进制。
#
# 这里改用 rsync：
#   -c/--checksum 逐内容比对，没变的文件完全不碰，增量构建照常生效；
#   --no-times 不给写出的文件设源 mtime，写出来的就是「当前时间」，cargo 必然重建；
#   --delete 让副本与仓库一致（副本没有 .git，仓库就是唯一事实源）。
#
# 用法：source "$ROOT/scripts/wsl_sync_lib.sh" && wsl_sync_tree "$ROOT" "$TREE"

# 同步源码；第三个参数为日志前缀。返回非 0 表示同步失败。
wsl_sync_tree() {
    local root="$1" tree="$2" label="${3:-sync}"
    command -v rsync >/dev/null || {
        echo "[${label}] 缺少 rsync：tar 会保留旧 mtime 让 cargo 跳过重建，不敢用它" >&2
        return 1
    }
    mkdir -p "${tree}"
    # bpf_rs/*.skel.rs 与 *.skel.hash 是 WSL 侧 clang 现生成的产物（不进 git）。
    # 若被 Windows 侧的旧副本同步覆盖，边跑边长教训：hash 与 skel 成对过期，
    # build.rs 判定“已是最新”直接跳过，新加的 map 永远不出现在 skeleton 里。
    rsync -rlpc --no-times --delete \
        --exclude=/target --exclude=/.git \
        --exclude=/node_modules --exclude=/landscape-webui/node_modules \
    --exclude=/landscape-types/node_modules \
        --exclude=/landscape-webui/dist --exclude=/.cache \
        --exclude='/landscape-ebpf/src/bpf_rs/*.skel.rs' \
        --exclude='/landscape-ebpf/src/bpf_rs/*.skel.hash' \
        "${root}/" "${tree}/" || {
        echo "[${label}] rsync 同步失败" >&2
        return 1
    }
    return 0
}
