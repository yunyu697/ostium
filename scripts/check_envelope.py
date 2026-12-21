#!/usr/bin/env python3
"""前端接口层「信封解包」静态检查。

为什么要它：基座拦截器 `applyInterceptors` 只剥到响应体一层，后端多数路由又包了一层
`{ code, message, data }`。于是 `get_xxx()` 直接 `return xxxAxios.get(...)` 时，调用方
拿到的是信封本身，业务字段读出来恒为 `undefined`，界面分支静默永不渲染；单测喂的是
已解包对象、页面又不报错，两层掩护把缺陷留住很久（Ostium 26.8.6 的 `list_apps.resource`、
26.8.10 的 Flow 审计 `dangling`）。

判据（只管 `landscape-webui/src/api/**`，测试文件除外）：
  1. axios 实例 = `axios.create(...)` 或 `applyInterceptors(...)` 的返回值；
  2. `return <实例>.<method>(...)` / `=> <实例>.<method>(...)` 判红——必须显式解包
     （`unwrap_body(...)`、`resp.data`、`body?.data ?? body` 之类，解包器对裸体是恒等）；
  3. 整份文件确属裸体响应时，用文件头声明 `// envelope: bare` 豁免，且须在声明里写明
     后端证据（哪个模块、为什么是裸体）。声明与代码同文件，改后端时不可能看不见；
  4. 声明了 bare 的文件里若又出现 `unwrap_body(` 调用，允许（个别接口可能是信封），
     但文件名本身进不了普通文件清单，避免「多加一行声明就绕过检查」。

退出码 0 = 全绿；1 = 有未声明的直返（逐条打印文件:行）。
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
API_DIR = ROOT / "landscape-webui" / "src" / "api"
SKIP_SUFFIXES = (".test.ts", ".spec.ts", ".d.ts")
BARE_MARK = "// envelope: bare"

INSTANCE_DEF = re.compile(
    r"^\s*(?:export\s+)?(?:const|let)\s+([A-Za-z_$][\w$]*)\s*(?::[^=]+)?=\s*"
    r"(?:applyInterceptors\(|axios\.create\()"
)
METHODS = ("get", "post", "put", "patch", "delete", "request")


def instances(text: str) -> list[str]:
    names = {"axios"}
    for line in text.splitlines():
        m = INSTANCE_DEF.match(line)
        if m:
            names.add(m.group(1))
    return sorted(names, key=len, reverse=True)


def scan_text(text: str) -> list[tuple[int, str]]:
    """返回 (行号, 行内容) 列表，只收「直返 axios 调用、未解包」的行。"""
    call = re.compile(
        r"(?:return|=>)\s+(?:await\s+)?(?:"
        + "|".join(re.escape(n) for n in instances(text))
        + r")\.("
        + "|".join(METHODS)
        + r")\s*\("
    )
    hits: list[tuple[int, str]] = []
    for no, line in enumerate(text.splitlines(), start=1):
        stripped = line.strip()
        if stripped.startswith("//") or stripped.startswith("*"):
            continue
        if call.search(line):
            hits.append((no, stripped))
    return hits


def declares_bare(text: str) -> bool:
    head = "\n".join(text.splitlines()[:12])
    return BARE_MARK in head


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
    offenders = 0
    bare: list[str] = []
    for path in files:
        text = path.read_text(encoding="utf-8")
        if declares_bare(text):
            bare.append(str(path.relative_to(ROOT)))
            continue
        for no, line in scan_text(text):
            offenders += 1
            print(f"{path.relative_to(ROOT)}:{no}: 直返未解包 → {line[:120]}")
    if offenders:
        print(
            f"结论: {offenders} 处接口直返 axios 响应，未解包 {{ data }} 信封；"
            "改用 unwrap_body(...) 或 body?.data ?? body",
            file=sys.stderr,
        )
        return 1
    extra = f"，其中 {len(bare)} 个文件声明为裸体（{', '.join(bare)}）" if bare else ""
    print(f"结论: {len(files)} 个接口文件无未声明直返{extra}")
    return 0


def self_test() -> int:
    """注入已知违规必须判红、已知正确写法必须放行——门禁自身也要有反证。"""
    cases = [
        (
            "直返未解包",
            'const apiAxios = axios.create({});\n'
            "export function f() {\n  return apiAxios.get('/x');\n}\n",
            1,
        ),
        (
            "箭头直返未解包",
            "const apiAxios = axios.create({});\n"
            "export const f = () => apiAxios.post('/x', {});\n",
            1,
        ),
        (
            "unwrap_body 解包",
            "const apiAxios = axios.create({});\n"
            "export function f() {\n  return unwrap_body(await apiAxios.get('/x'));\n}\n",
            0,
        ),
        (
            "resp.data 解包",
            "const apiAxios = axios.create({});\n"
            "export function f() {\n  const resp = await apiAxios.get('/x');\n  return resp.data;\n}\n",
            0,
        ),
        (
            "注释不算",
            "const apiAxios = axios.create({});\n// return apiAxios.get('/x')\n",
            0,
        ),
    ]
    failed = 0
    for name, text, want in cases:
        got = len(scan_text(text))
        ok = got == want
        failed += 0 if ok else 1
        print(f"  自检 {name}: 命中 {got}（期望 {want}）{'OK' if ok else 'FAIL'}")
    if not declares_bare(f"{BARE_MARK} —— 后端 Json(...) 直返\nconst a = 1;\n"):
        print("  自检 bare 标记: 未识别 FAIL")
        failed += 1
    else:
        print("  自检 bare 标记: 已识别 OK")
    if declares_bare("const a = 1;\n" * 14 + "// envelope: bare\nconst b = 2;\n"):
        print("  自检 bare 标记仅在文件头生效: FAIL")
        failed += 1
    else:
        print("  自检 bare 标记仅在文件头生效: OK")
    if failed:
        print(f"结论: 自检 {failed} 项未通过", file=sys.stderr)
        return 1
    print(f"结论: 自检 {len(cases) + 2} 项通过")
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    return check()


if __name__ == "__main__":
    sys.exit(main())
