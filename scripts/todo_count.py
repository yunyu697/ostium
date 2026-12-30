#!/usr/bin/env python3
"""TODO.md 表头数字的机器核对与结构闸。

背景：表头「待办 N·进行中 n·…」长期靠手记。手记的错法有两种，而且都静默：
(1) 某行把状态文字直接拼进上一列、或格里带未转义的 `|`，那一行就被切成 5/6 列，
    按状态词数行时数不到它——数字偏小而没人发现；
(2) 两行被并成一行，或一条格子断成两三行，整条待办从表里消失——
    数字偏小同样没人发现。
所以这里先查结构（每行列数必须等于本表表头列数），再由结构决定数字，最后拿数字核对表头。

判定依据（每条都写明会错在哪）：
- 列数闸：拿「本表表头的列数」当基准。会错在：把不含 `| ID |` 表头的表当数据表，
  或把 Markdown 里合法的非表格 `|` 文本当行——所以只认「以 `|` 起头且前面有 `| ID |` 表头」的行。
- 状态闸：4 列表末格必须以六个状态词之一开头。会错在：状态词前还有别的话（「…由 F5 收口时实测发现」
  这种把整句塞进状态列的写法）——真出现就报错，不猜。
- 3 列表归属：按所在段的标题归属（含「挂账」→ 挂账，含「判死」→ 作废），不按内容猜。
  会错在：新开一张 3 列表而段标题没这两个词——那时报错，逼着人来登记归属，不静默漏计。
- 表头闸：七个数字逐个比对，且六项之和必须等于「待办」。会错在：只比对其中一项就以为核过了。

用法：
    python3 scripts/todo_count.py --check      # 门禁用：结构 + 数字全对才 0
    python3 scripts/todo_count.py --write      # 只改表头数字（结构坏了照样报错）
    python3 scripts/todo_count.py --self-test  # 拿已知故障回放，证明闸会红
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_DOC = ROOT / "TODO.md"

STATUS = ("待开工", "进行中", "待验收", "已完成", "挂账", "已作废")

HEADER_RE = re.compile(
    r"\*\*待办 (\d+)·进行中 (\d+)·待验收 (\d+)·已完成 (\d+)·挂账 (\d+)·待开工 (\d+)·作废 (\d+)\*\*"
)
SUM_RE = re.compile(r"合计口径可核对：[0-9+]+=\d+")
SEP_RE = re.compile(r"^\|[\s\-:|]+\|?$")


def cells_of(line: str) -> list[str]:
    parts = re.split(r"(?<!\\)\|", line.strip())
    cells = [x.strip() for x in parts]
    if cells and cells[0] == "":
        cells = cells[1:]
    if cells and cells[-1] == "":
        cells = cells[:-1]
    return cells


def analyze(text: str) -> tuple[dict[str, int], list[str], int]:
    """返回（各状态计数、错误清单、数据行总数）。"""
    errors: list[str] = []
    counts = {k: 0 for k in STATUS}
    section = ""
    header_width: int | None = None
    rows = 0

    for lineno, line in enumerate(text.split("\n"), 1):
        s = line.strip()
        if s.startswith("#"):
            section = s.lstrip("#").strip()
            header_width = None
            continue
        if not s.startswith("|"):
            continue
        if SEP_RE.match(s):
            continue
        cells = cells_of(line)
        if not cells:
            continue
        if cells[0] == "ID":
            header_width = len(cells)
            continue
        if header_width is None:
            errors.append("L%d 表格行不属于任何 `| ID |` 表头：%s" % (lineno, s[:48]))
            continue
        rows += 1
        if len(cells) != header_width:
            errors.append(
                "L%d %s 有 %d 列，本表表头 %d 列（状态黏在前一格 / 格内有未转义的 |）"
                % (lineno, cells[0], len(cells), header_width)
            )
            continue
        if header_width == 4:
            status = cells[-1]
            keyword = next((k for k in STATUS if status.startswith(k)), None)
            if keyword is None:
                errors.append(
                    "L%d %s 状态列不以状态词开头：%s" % (lineno, cells[0], status[:36])
                )
            else:
                counts[keyword] += 1
        elif header_width == 3:
            # 先判「判死」再判「挂账」：段标题「已判死（2026-12-28 挂账清点）」两个词都有，
            # 顺序反了就会把已判死的 5 条记进挂账（第一版就是这么错的）。
            if "判死" in section:
                counts["已作废"] += 1
            elif "挂账" in section:
                counts["挂账"] += 1
            else:
                errors.append(
                    "L%d %s 在段「%s」的 3 列表里，该段没登记归属（挂账 / 判死）"
                    % (lineno, cells[0], section)
                )
        else:
            errors.append("L%d %s 表头 %d 列，没有这种表型" % (lineno, cells[0], header_width))

    return counts, errors, rows


def expected(counts: dict[str, int], rows: int) -> dict[str, int]:
    return {
        "待办": rows,
        "进行中": counts["进行中"],
        "待验收": counts["待验收"],
        "已完成": counts["已完成"],
        "挂账": counts["挂账"],
        "待开工": counts["待开工"],
        "作废": counts["已作废"],
    }


def check_header(text: str, want: dict[str, int]) -> list[str]:
    errors: list[str] = []
    match = HEADER_RE.search(text)
    if not match:
        return ["找不到表头数字行（`**待办 N·进行中 n·…·作废 n**`）"]
    order = ("待办", "进行中", "待验收", "已完成", "挂账", "待开工", "作废")
    for name, raw in zip(order, match.groups()):
        if int(raw) != want[name]:
            errors.append("表头 %s 写 %s，实数 %d" % (name, raw, want[name]))
    total = sum(want[k] for k in order[1:])
    if total != want["待办"]:
        errors.append(
            "六项之和 %d ≠ 待办 %d（有行还没计入或重复计入）" % (total, want["待办"])
        )
    return errors


def render_header_line(want: dict[str, int]) -> str:
    return (
        "**待办 {待办}·进行中 {进行中}·待验收 {待验收}·已完成 {已完成}"
        "·挂账 {挂账}·待开工 {待开工}·作废 {作废}**".format(**want)
    )


def rewrite_header(text: str, want: dict[str, int]) -> str:
    order = ("待办", "进行中", "待验收", "已完成", "挂账", "待开工", "作废")
    new_line = render_header_line(want)
    text = HEADER_RE.sub(new_line, text, count=1)
    expr = "+".join(str(want[k]) for k in order[1:]) + "=" + str(want["待办"])
    text = SUM_RE.sub("合计口径可核对：" + expr, text, count=1)
    return text


GOOD = """# x

**待办 3·进行中 1·待验收 1·已完成 1·挂账 0·待开工 0·作废 0**

## A

| ID | 内容 | 出口判据 | 状态 |
| --- | --- | --- | --- |
| X-1 | 甲 `a\\|b` | 判据一 | 进行中（2026-12-31） |
| X-2 | 乙 | 判据二 | 已完成（2026-12-31） |
| X-3 | 丙 | 判据三 | 待验收（2026-12-31） |
"""


def self_test() -> int:
    failures = 0

    def expect_red(name: str, text: str, needle: str) -> None:
        nonlocal failures
        counts, errors, rows = analyze(text)
        want = expected(counts, rows)
        errors = errors + check_header(text, want)
        hit = any(needle in e for e in errors)
        if hit:
            print("  红 ✓ %s" % name)
        else:
            print("  红 ✗ %s（没报出「%s」，实际：%s）" % (name, needle, errors))
            failures += 1

    counts, errors, rows = analyze(GOOD)
    want = expected(counts, rows)
    errors = errors + check_header(GOOD, want)
    if errors:
        print("  绿 ✗ 正常样例被误判：%s" % errors)
        failures += 1
    else:
        print("  绿 ✓ 正常样例（含转义 | 的格）不报错")

    expect_red(
        "状态黏进上一列",
        GOOD.replace("| 判据三 | 待验收（2026-12-31）", "| 判据三 待验收（2026-12-31）"),
        "列",
    )
    expect_red(
        "格内有未转义的 |",
        GOOD.replace("| 乙 | 判据二", "| 乙 | 判据二 a|b"),
        "列",
    )
    expect_red("表头数字偏小", GOOD.replace("待办 3", "待办 2"), "待办")
    expect_red("状态列缺状态词", GOOD.replace("| 判据二 | 已完成", "| 判据二 | 完"), "状态列")
    expect_red(
        "3 列表没登记归属",
        GOOD + "\n## 新表\n\n| ID | 内容 | 说明 |\n| --- | --- | --- |\n| Y-1 | 丁 | 戊 |\n",
        "没登记归属",
    )

    # 段标题同时含「挂账」「判死」时不许把判死记进挂账（第一版真错在这里）
    both = (
        GOOD
        + "\n## 已判死（2026-12-28 挂账清点）\n\n| ID | 原挂账内容 | 判死依据 |\n| --- | --- | --- |\n| Z-1 | 己 | 庚 |\n"
    )
    counts, _errors, _rows = analyze(both)
    if counts["已作废"] == 1 and counts["挂账"] == 0:
        print("  归段 ✓ 段标题同时含「挂账」「判死」时记作废")
    else:
        print("  归段 ✗ 已判死表被记成挂账（挂账 %d / 作废 %d）" % (counts["挂账"], counts["已作废"]))
        failures += 1
    return 1 if failures else 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--path", default=str(DEFAULT_DOC))
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    path = Path(args.path)
    text = path.read_text(encoding="utf-8")
    counts, errors, rows = analyze(text)
    want = expected(counts, rows)

    if args.write:
        if errors:
            print("\n".join(errors))
            print("结构还没修好，不写表头")
            return 1
        new_text = rewrite_header(text, want)
        if new_text != text:
            path.write_text(new_text, encoding="utf-8", newline="\n")
            print("表头已按实数改写：%s" % render_header_line(want))
        else:
            print("表头已与实数一致，无需改写")
        return 0

    errors = errors + check_header(text, want)
    line = render_header_line(want)
    if errors:
        print("\n".join("FAIL " + e for e in errors))
        print("应为：" + line)
        return 1
    print("OK 数据行 %d；%s" % (rows, line))
    return 0


if __name__ == "__main__":
    sys.exit(main())
