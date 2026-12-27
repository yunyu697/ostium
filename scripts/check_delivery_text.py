#!/usr/bin/env python3
"""交付文案门禁：文档里不得出现字面的交付工具标签。

规则（全局交付边界）：
  present_files / present_cards 只能作为工具调用发出；
  正文/文档里出现字面 `<present_files` / `<present_cards` 就是写错了，
  它会被当成普通文本渲染给用户，交付等于没发生。

本脚本只查仓库内文档（.md/.html/.txt），代码块（``` 或 <pre> 内）豁免。
用法：
  python3 scripts/check_delivery_text.py <file>...
  python3 scripts/check_delivery_text.py            # 查暂存区
"""
import subprocess
import sys

BAD = ("<present_files", "<present_cards")
EXTS = (".md", ".html", ".txt")


def staged():
    out = subprocess.check_output(
        ["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR"], text=True
    )
    return [p for p in out.splitlines() if p.strip().lower().endswith(EXTS)]


def scan(path):
    hits = []
    in_code = False
    in_pre = False
    try:
        lines = open(path, encoding="utf-8", errors="replace").read().splitlines()
    except OSError:
        return hits
    for no, line in enumerate(lines, 1):
        s = line.strip()
        if s.startswith("```"):
            in_code = not in_code
            continue
        if "<pre" in s:
            in_pre = True
        if "</pre" in s:
            in_pre = False
        if in_code or in_pre:
            continue
        for bad in BAD:
            if bad in line:
                hits.append((no, bad, s[:120]))
                break
    return hits


def main():
    targets = sys.argv[1:] or staged()
    bad = 0
    for path in targets:
        for no, tag, text in scan(path):
            bad += 1
            print("✗ %s:%d 正文出现字面 %s —— 它是工具调用，不是正文标签" % (path, no, tag))
            print("    %s" % text)
    if bad:
        print("✗ 交付文案门禁未过：%d 处" % bad)
        return 1
    print("✓ 交付文案门禁通过（%d 个文件）" % len(targets))
    return 0


if __name__ == "__main__":
    sys.exit(main())
