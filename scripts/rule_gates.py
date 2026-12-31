#!/usr/bin/env python3
"""规则→闸 对照表体检（AGENTS.md 硬句 ↔ 可执行闸）。

为什么要它：AGENTS.md 里带「必须/禁止/一律/不得/不允许」的硬句有一百多条，
但哪些有闸、哪些只靠人记，此前没有任何一张表。2026-12-31 WSL 体积守卫就是
「规则写在文档里、闸是独立脚本、发布链从不调用」，vhdx 长到 174 GB 把宿主盘写爆。
本脚本把硬句逐条收进 docs/design/rules-gates.tsv，并保证：
  - 每一条硬句都必须入表（没入表 = 红）；
  - 标了「有闸」的，闸必须真实存在且被门禁/发布链接上（解析不到 = 红）；
  - 「无闸待补」逐条列出条数，不假装通过。

用法：
  python3 scripts/rule_gates.py            # 体检（红 = exit 1）
  python3 scripts/rule_gates.py --init     # 把新出现的硬句以「无闸待补」追加进表
  python3 scripts/rule_gates.py --list     # 列出缺口
"""
from __future__ import annotations

import hashlib
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AGENTS = ROOT / "AGENTS.md"
REGISTRY = ROOT / "docs/design/rules-gates.tsv"
CI_LOCAL = ROOT / "scripts/ci_local.sh"
RELEASE = ROOT / "scripts/release_220.sh"

HARD_RE = re.compile(r"必须|禁止|一律|不得|不允许")
STATES = ("有闸", "无闸待补", "已废", "人工")

# 硬句里明写了闸的行：自动落「有闸」。只在文字确实点到那个闸时才写，不靠猜。
AUTO = [
    ("python3 scripts/render_progress.py", "有闸", "gate:docs", "§10.5 改 PROGRESS.md 同轮重渲染"),
    ("check_api_interceptors.py", "有闸", "script:scripts/check_api_interceptors.py", "§11 接口层拦截器接线"),
    ("check_host_disk", "有闸", "fn:check_host_disk", "§11 构建盘宿主侧体积判据"),
]


def hard_lines() -> list[tuple[int, str]]:
    lines = AGENTS.read_text(encoding="utf-8").splitlines()
    out = []
    for i, line in enumerate(lines, 1):
        if line.startswith("## 12."):
            break
        if HARD_RE.search(line):
            out.append((i, line.strip()))
    return out


def rid(line: str) -> str:
    return "R-" + hashlib.sha1(line.encode("utf-8")).hexdigest()[:8]


def gates_in_ci() -> set[str]:
    names = set()
    text = CI_LOCAL.read_text(encoding="utf-8")
    for m in re.finditer(r"^\s*run_gate\s+(\S+)", text, re.M):
        names.add(m.group(1))
    return names


def referenced(needle: str) -> bool:
    paths = [CI_LOCAL, RELEASE, ROOT / ".githooks/pre-commit"]
    for p in paths:
        if p.exists() and needle in p.read_text(encoding="utf-8", errors="ignore"):
            return True
    return False


def fn_defined(name: str) -> bool:
    if not RELEASE.exists():
        return False
    return re.search(r"^%s\(\)\s*\{" % re.escape(name), RELEASE.read_text(encoding="utf-8"), re.M) is not None


def resolve(tokens: str) -> list[str]:
    """返回解析不到的词；空列表 = 全部可解析。"""
    bad = []
    ci = gates_in_ci()
    for tok in tokens.split():
        kind, _, val = tok.partition(":")
        if kind == "gate":
            if val not in ci:
                bad.append(tok)
        elif kind == "script":
            if not (ROOT / val).exists() or not referenced(Path(val).name):
                bad.append(tok)
        elif kind == "fn":
            if not fn_defined(val):
                bad.append(tok)
        else:
            bad.append(tok)
    return bad


def load_registry() -> dict[str, dict[str, str]]:
    rows: dict[str, dict[str, str]] = {}
    if not REGISTRY.exists():
        return rows
    for ln in REGISTRY.read_text(encoding="utf-8").splitlines():
        if not ln.strip() or ln.startswith("#"):
            continue
        parts = ln.split("\t")
        if len(parts) < 4:
            continue
        rows[parts[0]] = {"state": parts[1], "gate": parts[2], "note": parts[3]}
    return rows


def save_registry(rows: dict[str, dict[str, str]], order: list[str]) -> None:
    out = ["# id\tstate\tgate\tnote（由 scripts/rule_gates.py --init 追加，state 手改）"]
    seen = set()
    for r in order:
        if r in rows and r not in seen:
            seen.add(r)
            v = rows[r]
            out.append(f"{r}\t{v['state']}\t{v['gate']}\t{v['note']}")
    for r, v in rows.items():
        if r not in seen:
            out.append(f"{r}\t{v['state']}\t{v['gate']}\t{v['note']}")
    REGISTRY.write_text("\n".join(out) + "\n", encoding="utf-8")


def write_md(lines: list[tuple[int, str]], rows: dict[str, dict[str, str]]) -> None:
    md = ROOT / "docs/design/rules-gates.md"
    out = [
        "# AGENTS.md 硬句 → 闸 对照表",
        "",
        "> 由 `python3 scripts/rule_gates.py --md` 从 `rules-gates.tsv` 与 AGENTS.md 生成，别手改。",
        "> 状态：有闸（闸被门禁/发布链接上，可解析）/ 无闸待补（缺口）/ 人工（必须人判）/ 已废。",
        "",
        "| 行 | ID | 状态 | 闸 | 硬句 |",
        "| --- | --- | --- | --- | --- |",
    ]
    for ln, line in lines:
        r = rid(line)
        v = rows.get(r, {"state": "未入表", "gate": "", "note": ""})
        txt = line.replace("|", "\\|")
        if len(txt) > 110:
            txt = txt[:110] + "…"
        out.append(f"| {ln} | {r} | {v['state']} | {v['gate'] or '—'} | {txt} |")
    md.write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"[rule-gates] 写入 {md.relative_to(ROOT)}（{len(lines)} 行）")


def main() -> int:
    args = set(sys.argv[1:])
    lines = hard_lines()
    ids = [rid(line) for _, line in lines]
    rows = load_registry()

    if "--init" in args:
        added = 0
        for ln, line in lines:
            r = rid(line)
            if r in rows:
                continue
            state, gate, note = "无闸待补", "", ""
            for kw, st, gt, nt in AUTO:
                if kw in line:
                    state, gate, note = st, gt, nt
                    break
            rows[r] = {"state": state, "gate": gate, "note": note or line[:60]}
            added += 1
        save_registry(rows, ids)
        print(f"[rule-gates] 追加 {added} 条，共 {len(rows)} 条")
        return 0

    if "--md" in args:
        write_md(lines, rows)
        return 0

    errs: list[str] = []
    missing = [rid(l) for _, l in lines if rid(l) not in rows]
    for r in missing:
        errs.append(f"未入表：{r}")
    counts = {s: 0 for s in STATES}
    gaps = []
    for ln, line in lines:
        r = rid(line)
        if r not in rows:
            continue
        v = rows[r]
        if v["state"] not in STATES:
            errs.append(f"状态非法：{r} state={v['state']}")
            continue
        counts[v["state"]] += 1
        if v["state"] == "有闸":
            bad = resolve(v["gate"])
            if bad:
                errs.append(f"有闸但解析不到：{r} → {' '.join(bad)}")
        if v["state"] == "无闸待补":
            gaps.append((ln, r, line[:70]))

    print("[rule-gates] 硬句 %d 条：有闸 %d / 无闸待补 %d / 人工 %d / 已废 %d"
          % (len(lines), counts["有闸"], counts["无闸待补"], counts["人工"], counts["已废"]))
    if "--list" in args:
        for ln, r, t in gaps:
            print(f"  AGENTS.md:{ln}  {r}  {t}")
    for e in errs:
        print("  ✗ " + e)
    if errs:
        print("[rule-gates] 红：%d 项，先 --init 入表或修 gate 引用" % len(errs))
        return 1
    print("[rule-gates] 表结构通过（无闸待补的 %d 条是待办缺口，不等于已覆盖）" % counts["无闸待补"])
    return 0


if __name__ == "__main__":
    sys.exit(main())
