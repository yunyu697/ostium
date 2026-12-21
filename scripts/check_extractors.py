#!/usr/bin/env python3
"""后端提取器「框架原文直出」静态检查。

为什么要它：axum 的 `Path<T>` / `Query<T>` 解析失败时，rejection 走框架默认响应，
回一句纯文本 `Invalid URL: Cannot parse value at index 1 with value "True" to a bool`
或 `Failed to deserialize query string: …`。这既是内部措辞外泄，也不带项目的
`error_id`，客户端只能按字符串猜。Ostium 26.8.12 修了三处 `Path`，26.8.13 把 `Query`
一并收进 `ApiQuery`，但这是「改一处漏一片」的高发点，必须让判据挡住新增。

判据（只看 `landscape-webserver/src/**`，`api.rs` 本身除外）：
  1. `Query<…>` 一律判红 —— 用 `ApiQuery<…>`（`ApiQuery` 把 rejection 转成
     `request.invalid_query` / 400，框架原文只进 `tracing::debug!`）；
  2. 带类型的 `Path<…>` 判红 —— 用 `ApiPath<…>`；`Path<String>` 放行，
     因为字符串段不存在解析失败；
  3. `Path<(…)>` 元组等一切非 `String` 的形态都算带类型。

自带 `--self-test`：注入已知违规必须判红，判据自己失效时先红，不静默当绿。

退出码 0 = 全绿；1 = 有违规（逐条打印 文件:行: 原文）。
"""
from __future__ import annotations

import re
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "landscape-webserver" / "src"
SKIP_FILES = {"api.rs"}

RAW_QUERY = re.compile(r"(?<!Api)\bQuery\s*<")
RAW_TYPED_PATH = re.compile(r"(?<!Api)\bPath\s*<\s*(?!String\s*>)")


def scan_text(text: str) -> list[tuple[int, str, str]]:
    """返回 [(行号, 规则, 原文)]。"""
    hits: list[tuple[int, str, str]] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        code = line.split("//", 1)[0]
        if RAW_QUERY.search(code):
            hits.append((lineno, "raw_query", line.strip()))
        elif RAW_TYPED_PATH.search(code):
            hits.append((lineno, "raw_typed_path", line.strip()))
    return hits


def scan_repo() -> list[tuple[Path, int, str, str]]:
    hits = []
    for path in sorted(SRC.rglob("*.rs")):
        if path.name in SKIP_FILES:
            continue
        for lineno, rule, line in scan_text(path.read_text(encoding="utf-8")):
            hits.append((path, lineno, rule, line))
    return hits


def self_test() -> int:
    cases = [
        ("async fn f(Query(q): Query<Foo>) {}", "raw_query"),
        ("async fn f(axum::extract::Query(q): Query<Foo>) {}", "raw_query"),
        ("async fn f(Path(id): Path<Uuid>) {}", "raw_typed_path"),
        ("async fn f(Path((a, b)): Path<(String, String)>) {}", "raw_typed_path"),
    ]
    passed = 0
    for text, expect in cases:
        got = scan_text(text)
        if not got or got[0][1] != expect:
            print(f"SELFTEST FAIL: {text!r} 期望 {expect}，实得 {got}")
            return 1
        passed += 1
    # 反证：合规写法必须放行
    ok_cases = [
        "async fn f(ApiQuery(q): ApiQuery<Foo>) {}",
        "async fn f(ApiPath(id): ApiPath<Uuid>) {}",
        "async fn f(Path(name): Path<String>) {}",
        "// Query<Foo> 只在注释里出现不算",
    ]
    for text in ok_cases:
        if scan_text(text):
            print(f"SELFTEST FAIL: 合规写法被判红：{text!r}")
            return 1
        passed += 1
    tmp = tempfile.mkdtemp(prefix="check-extractors-")
    try:
        probe = Path(tmp) / "probe.rs"
        probe.write_text("async fn f(Query(q): Query<Foo>) {}\n", encoding="utf-8")
        if not scan_text(probe.read_text(encoding="utf-8")):
            print("SELFTEST FAIL: 真实文件读回后应判红")
            return 1
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    print(f"self-test OK：{passed} 项（4 条违规判红 + 4 条合规放行 + 文件读回）")
    return 0


def main() -> int:
    if "--self-test" in sys.argv:
        return self_test()
    hits = scan_repo()
    if not hits:
        print("extractor check OK：无裸 Query<、无带类型 Path<")
        return 0
    for path, lineno, rule, line in hits:
        hint = "改用 ApiQuery<…>" if rule == "raw_query" else "改用 ApiPath<…>（Path<String> 可留）"
        print(f"{path.relative_to(ROOT)}:{lineno}: {hint} :: {line}")
    print(f"\n共 {len(hits)} 处：框架 rejection 会把内部措辞直出给客户端")
    return 1


if __name__ == "__main__":
    sys.exit(main())
