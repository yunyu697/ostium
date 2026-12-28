#!/usr/bin/env python3
"""文档切词损伤体检（CL-5）。

历史编辑把「反引号 + 转义字母」当成真转义执行过（`\\n` 变真换行、`\\v` 变垂直制表、
`\\f` 变换页、`\\e` 变 ESC、`\\a` 变 BEL、`\\t` 变制表符），在中文 md 里留下两类损伤：

1. 控制字符残留：C0 里除正常的制表 / 换行 / 回车以外的字节，本身就是被吃掉的转义字母；
2. 断词：`v-if` 被吃成 `-if`、`n-card` 被吃成 `-card` 这类少了首字母的记号。

判据是 0 命中；命中时打印 文件:行:列 + 上下文，退出码 1。命令行参数可传待扫目录。
"""

import re
import sys
from pathlib import Path

DEFAULT_ROOT = Path(__file__).resolve().parent.parent / "docs"

ALLOWED = {0x09, 0x0A, 0x0D}  # 制表 / 换行 / 回车
ESCAPE_LETTER = {0x07: "a", 0x08: "b", 0x0B: "v", 0x0C: "f", 0x1B: "e"}
CJK = re.compile(r"[\u3000-\u303f\u4e00-\u9fff\uff00-\uffef]")
BARE_DIRECTIVE = re.compile(r"-[a-z][a-z0-9]*")
LINE_START_DASH = re.compile(r"^-[a-z]")


def scan(path: Path):
    hits = []
    text = path.read_bytes().decode("utf-8")
    for lineno, line in enumerate(text.split("\n"), 1):
        line = line.rstrip("\r")
        for col, ch in enumerate(line):
            code = ord(ch)
            if (code < 0x20 and code not in ALLOWED) or code == 0x7F:
                hits.append((lineno, col, "U+%04X 控制字符（应为字母 %s）"
                             % (code, ESCAPE_LETTER.get(code, "?")), line, col))
        for m in BARE_DIRECTIVE.finditer(line):
            before = line[m.start() - 1] if m.start() else ""
            after = line[m.end()] if m.end() < len(line) else ""
            if before and CJK.match(before) and (CJK.match(after) or after == ""):
                hits.append((lineno, m.start(), "断词（缺首字母）", line, m.start()))
        if LINE_START_DASH.match(line):
            hits.append((lineno, 0, "行首断词（缺首字母）", line, 0))
    return hits


def main():
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_ROOT
    files = sorted(root.rglob("*.md"))
    total = 0
    for path in files:
        for lineno, col, kind, line, pos in scan(path):
            total += 1
            ctx = line[max(0, pos - 30):pos + 45]
            print("%s:%d:%d  %s  [%s]" % (path, lineno, col, kind, ctx.strip()))
    print("\n扫描 %d 份 md，命中 %d 处" % (len(files), total))
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
