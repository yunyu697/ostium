#!/usr/bin/env bash
#
# 一条命令开启本仓库的 git 钩子（pre-commit / pre-push）。
#
# 为什么要有：钩子只在一个 clone 里生效，`git config core.hooksPath .githooks`
# 此前只写在两个钩子文件的注释里——换机、重新 clone、新会话都得靠人记得手敲。
# 2026-12-31 加静态闸 R-d9761c97 查的就是这件事，可这条硬句当时连一个可执行入口都没有：
# 闸在 CI 上也无从判定「本机配没配」。这里把入口补上，让「配钩子」从口头约定
# 变成一条能敲的命令，CI 侧则检查这个入口存在且写得对。
#
# 用法：bash scripts/install_hooks.sh   （幂等，可重复跑）
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}" || exit 1

if ! git rev-parse --git-dir >/dev/null 2>&1; then
    echo "不是 git 仓库（源码包 / 构建副本）：跳过钩子安装，无需处理" >&2
    exit 0
fi

git config core.hooksPath .githooks || exit 1
got="$(git config --get core.hooksPath)"
if [[ "${got}" != ".githooks" ]]; then
    echo "安装失败：core.hooksPath=${got:-未设置}，应为 .githooks" >&2
    exit 1
fi

for h in pre-commit pre-push; do
    mode="$(git ls-files -s ".githooks/${h}" 2>/dev/null | awk '{print $1}')"
    if [[ "${mode}" != "100755" ]]; then
        echo "钩子 .githooks/${h} 在 git 索引里的模式是 ${mode:-未跟踪}，不是 100755：git 会静默跳过它" >&2
        echo "修法：chmod +x .githooks/${h} && git add --chmod=+x .githooks/${h}" >&2
        exit 1
    fi
done

echo "钩子已启用：core.hooksPath=.githooks（${ROOT}）"
