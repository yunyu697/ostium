#!/usr/bin/env python3
"""前端接口层「拦截器接线」静态检查。

为什么要它：接口层用 `axios.create(...)` 起私有实例时必须过 `applyInterceptors(...)`，
否则这个实例**不带 Authorization 头**、不处理 401 跳登录、不接 X-Refresh-Token，
表现是页面一进就 401（`auth.missing_header`），而单测与类型检查全绿——因为没人跑真浏览器。
Ostium 26.8.14 的 `/network/wifi-guest-ap` 就是这么整页读不出数据的。

判据（只看 `landscape-webui/src/api/**`，测试文件除外）：
  `axios.create(` 出现次数必须等于 `applyInterceptors(` 出现次数（后者含 import 之外的调用）。

退出码 0 = 全绿；1 = 有实例没接线（逐条打印文件与计数）。
"""
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
API_DIR = ROOT / "landscape-webui" / "src" / "api"
SKIP_SUFFIXES = (".test.ts", ".spec.ts", ".d.ts")


def scan_text(text: str) -> tuple[int, int]:
    """(axios.create 次数, applyInterceptors 调用次数)。"""
    return text.count("axios.create("), text.count("applyInterceptors(")


def offenders_in(text: str) -> bool:
    created, wrapped = scan_text(text)
    return created > wrapped


def api_files() -> list[Path]:
    if not API_DIR.is_dir():
        return []
    return [
        p
        for p in sorted(API_DIR.rglob("*"))
        if p.suffix in {".ts", ".tsx"} and not p.name.endswith(SKIP_SUFFIXES)
    ]


def check() -> int:
    files = api_files()
    if not files:
        print(f"找不到接口文件：{API_DIR}", file=sys.stderr)
        return 1
    bad = 0
    for path in files:
        text = path.read_text(encoding="utf-8")
        created, wrapped = scan_text(text)
        if created > wrapped:
            bad += 1
            print(
                f"{path.relative_to(ROOT)}: axios.create {created} 处、"
                f"applyInterceptors {wrapped} 处 → 有实例没接线"
            )
    if bad:
        print(
            f"结论: {bad} 个接口文件起了未接线的 axios 实例；"
            "改用 applyInterceptors(axios.create({...}))",
            file=sys.stderr,
        )
        return 1
    print(f"结论: {len(files)} 个接口文件全部走 applyInterceptors")
    return 0


def self_test() -> int:
    cases = [
        ("裸 axios.create", 'const api = axios.create({ baseURL: "/x" });\n', True),
        (
            "已接线",
            'import { applyInterceptors } from "@/api";\n'
            'const api = applyInterceptors(axios.create({ baseURL: "/x" }));\n',
            False,
        ),
        (
            "两个实例只接一个",
            'const a = applyInterceptors(axios.create({}));\n'
            'const b = axios.create({});\n',
            True,
        ),
        ("没有实例（只用 fetch）", "export const x = 1;\n", False),
    ]
    failed = 0
    for name, text, want in cases:
        got = offenders_in(text)
        ok = got == want
        failed += 0 if ok else 1
        print(f"  自检 {name}: 判红={got}（期望 {want}）{'OK' if ok else 'FAIL'}")
    if failed:
        print(f"结论: 自检 {failed} 项未通过", file=sys.stderr)
        return 1
    print(f"结论: 自检 {len(cases)} 项通过")
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    return check()


if __name__ == "__main__":
    sys.exit(main())
