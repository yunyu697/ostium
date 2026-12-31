#!/usr/bin/env python3
"""核对「网络平面即时写入 → 安全模式 commit-confirm」盘点表。

判据：
- 扫描本文件 SCOPED 列出的域路由源码，枚举全部非 GET 的 `#[utoipa::path]` handler；
- 每个入口必须在 `docs/design/audit-2026-12-30-r2/network-write-guard.tsv`
  中登记一行，三选一：`guard`（整段路由由中间件接入 commit-confirm）、
  `handler`（handler 内逐操作判定并接入 commit-confirm）、`exempt`（写明不接入理由）；
- 未登记的写入口 = 红（新增写入口不得静默绕过防护）；
- 盘点表里多出的行 = 红（表过期，删除或改正）。

用法：
  python3 scripts/check_network_write_guard.py
  python3 scripts/check_network_write_guard.py --self-test
  python3 scripts/check_network_write_guard.py --list
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "docs/design/audit-2026-12-30-r2/network-write-guard.tsv"

# (目录, glob, 完整路径前缀)
SCOPED = [
    ("landscape-webserver/src/services", "*.rs", "/services"),
    ("landscape-webserver/src/dns", "*.rs", "/dns"),
    ("landscape-webserver/src/firewall", "*.rs", "/firewall"),
    ("landscape-webserver/src/nat", "*.rs", "/nat"),
    ("landscape-webserver/src/flow", "*.rs", "/flow"),
    ("landscape-webserver/src/upnp", "api.rs", "/upnp"),
    ("landscape-webserver/src/upnp", "dmz.rs", "/upnp"),
    ("landscape-webserver/src/system", "dns_config.rs", "/system"),
    ("landscape-webserver/src/system", "management_access.rs", "/system"),
    ("landscape-webserver/src/system", "wan_failover.rs", "/system"),
    ("landscape-webserver/src/system", "wan_quality.rs", "/system"),
    ("landscape-webserver/src", "interfaces.rs", "/interfaces"),
]

HTTP_METHODS = {"get", "post", "put", "delete", "patch"}

# guard=中间件接入；handler=handler 内逐操作判定接入；exempt=不接入（须写理由）
MODES = ("guard", "handler", "exempt")


def parse_routes(text: str) -> list[tuple[str, str, str]]:
    """返回 (METHOD, path, handler)，仅非 GET；按 utoipa 属性配对括号解析。"""
    out: list[tuple[str, str, str]] = []
    needle = "#[utoipa::path("
    idx = 0
    while True:
        start = text.find(needle, idx)
        if start < 0:
            break
        i = start + len(needle)
        depth = 1
        while i < len(text) and depth > 0:
            ch = text[i]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            elif ch == '"':
                i += 1
                while i < len(text):
                    if text[i] == "\\":
                        i += 2
                        continue
                    if text[i] == '"':
                        break
                    i += 1
            i += 1
        if depth != 0:
            break
        attr = text[start + len(needle) : i - 1]
        idx = i
        method_m = re.search(r"^\s*([a-z]+)\b", attr)
        if not method_m or method_m.group(1) not in HTTP_METHODS:
            continue
        # 属性后面紧跟（可能带 doc/其他属性）handler 定义
        tail = text[i : i + 2000]
        fn_m = re.search(
            r"\b(?:pub(?:\s*\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)", tail
        )
        if not fn_m:
            continue
        path_m = re.search(r"\bpath\s*=\s*\"([^\"]+)\"", attr)
        if not path_m:
            continue
        method = method_m.group(1)
        if method == "get":
            continue
        out.append((method.upper(), path_m.group(1), fn_m.group(1)))
    return out


def discovered_endpoints() -> list[tuple[str, str, str, str]]:
    rows: list[tuple[str, str, str, str]] = []
    for dir_rel, pattern, prefix in SCOPED:
        folder = ROOT / dir_rel
        for file in sorted(folder.glob(pattern)):
            if not file.is_file():
                continue
            for method, path, handler in parse_routes(file.read_text(encoding="utf-8")):
                full_path = prefix + path
                rows.append((method, full_path, handler, str(file.relative_to(ROOT))))
    rows.sort(key=lambda r: (r[1], r[0], r[0]))
    return rows


def parse_manifest(text: str, source: str = "盘点表") -> list[tuple[str, str, str, str]]:
    rows: list[tuple[str, str, str, str]] = []
    seen: set[tuple[str, str]] = set()
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        cols = raw.rstrip("\n").split("\t")
        if len(cols) != 4:
            raise ValueError(
                f"{source}第 {lineno} 行应为 4 列（mode/method/path/note），实际 {len(cols)} 列"
            )
        mode, method, route, note = (c.strip() for c in cols)
        if mode not in MODES:
            raise ValueError(f"{source}第 {lineno} 行 mode 只能是 {" / ".join(MODES)}，实际 {mode!r}")
        if not method or not route:
            raise ValueError(f"{source}第 {lineno} 行 method/path 不能为空")
        if not note:
            raise ValueError(f"{source}第 {lineno} 行 note 不能为空（未接入项不得静默）")
        key = (method.upper(), route)
        if key in seen:
            raise ValueError(f"{source}第 {lineno} 行重复登记：{key}")
        seen.add(key)
        rows.append((mode, method.upper(), route, note))
    return rows


def load_manifest(path: Path) -> list[tuple[str, str, str, str]]:
    if not path.is_file():
        raise ValueError(f"盘点表不存在：{path}")
    return parse_manifest(path.read_text(encoding="utf-8"), source="")


def compare(discovered, manifest) -> tuple[dict[str, int], list[str]]:
    manifest_by_key = {(m, p): (mode, note) for mode, m, p, note in manifest}
    errors: list[str] = []

    for method, route, handler, file_rel in discovered:
        entry = manifest_by_key.get((method, route))
        if entry is None:
            errors.append(
                f"未登记写入口 {method} {route}（{file_rel}::{handler}）— "
                "必须写入 network-write-guard.tsv 的 guard 或 exempt"
            )
    discovered_keys = {(m, p) for m, p, _, _ in discovered}
    for method, route in sorted(manifest_by_key):
        if (method, route) not in discovered_keys:
            errors.append(f"盘点表过期 {method} {route} — 源码里已无该写入口")

    counts = {mode: sum(1 for m, _, _, _ in manifest if m == mode) for mode in MODES}
    return counts, errors


def check(manifest_path: Path = MANIFEST) -> tuple[dict[str, int], list[str]]:
    return compare(discovered_endpoints(), load_manifest(manifest_path))


def self_test() -> int:
    failures: list[str] = []

    fixture = """
#[utoipa::path(
    post,
    path = "/rules",
    responses((status = 200, description = "ok"))
)]
async fn add_rule() {}

#[utoipa::path(
    get,
    path = "/rules",
    responses((status = 200, description = "ok"))
)]
async fn list_rules() {}

#[utoipa::path(
    delete,
    path = "/rules/{id}",
    responses((status = 200, description = "ok"))
)]
pub async fn delete_rule() {}
"""
    parsed = parse_routes(fixture)
    if parsed != [
        ("POST", "/rules", "add_rule"),
        ("DELETE", "/rules/{id}", "delete_rule"),
    ]:
        failures.append(f"parse_routes 结果不符合预期：{parsed}")

    try:
        rows = parse_manifest("guard\tPOST\t/rules\tinit-baseline\n")
        if rows != [("guard", "POST", "/rules", "init-baseline")]:
            failures.append(f"parse_manifest 读取异常：{rows}")
    except ValueError as exc:
        failures.append(f"合法盘点表被误判：{exc}")

    for name, content, needle in [
        ("缺 note", "guard\tPOST\t/rules\t\n", "note 不能为空"),
        ("非法 mode", "allow\tPOST\t/rules\tn\n", "mode 只能是"),
        ("重复行", "guard\tPOST\t/rules\ta\nguard\tPOST\t/rules\tb\n", "重复登记"),
        ("列数不对", "guard\tPOST\t/rules\n", "应为 4 列"),
    ]:
        try:
            parse_manifest(content)
            failures.append(f"{name} 未报错")
        except ValueError as exc:
            if needle not in str(exc):
                failures.append(f"{name} 报错文案不含 {needle!r}：{exc}")

    # compare 判据：源码新增入口未登记必红；盘点表多出/过期必红。
    discovered = [("POST", "/dns/rules", "add_dns_rules", "dns/rules.rs")]
    _, missing = compare(discovered, [])
    if not any("未登记写入口" in e for e in missing):
        failures.append(f"未登记的写入口未报红：{missing}")
    _, stale = compare(
        [],
        [("guard", "POST", "/dns/rules", "init-baseline-dns-rules")],
    )
    if not any("盘点表过期" in e for e in stale):
        failures.append(f"过期盘点行未报红：{stale}")
    counts, clean = compare(
        discovered,
        [("guard", "POST", "/dns/rules", "init-baseline-dns-rules")],
    )
    if clean or counts != {"guard": 1, "handler": 0, "exempt": 0}:
        failures.append(f"一致的盘点结果被误判：{(counts, clean)}")
    # handler 口径必须被认作「已接入」，否则接口域的逐操作守卫会被当成漏登记
    counts, clean = compare(
        discovered,
        [("handler", "POST", "/dns/rules", "handler-level ensure_session_kept")],
    )
    if clean or counts["handler"] != 1:
        failures.append(f"handler 登记未被接受：{(counts, clean)}")

    if failures:
        for item in failures:
            print(f"SELFTEST FAIL: {item}", file=sys.stderr)
        return 1
    print("check_network_write_guard self-test: PASS")
    return 0

def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.list:
        for method, route, handler, file_rel in discovered_endpoints():
            print(f"{method}\t{route}\t{handler}\t{file_rel}")
        return 0
    try:
        counts, errors = check()
    except ValueError as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if errors:
        for error in errors:
            print(f"FAIL: {error}", file=sys.stderr)
        return 1
    total = sum(counts.values())
    detail = " ".join(f"{mode}={counts[mode]}" for mode in MODES)
    print(f"network-write-guard 盘点表一致：{detail} 合计={total}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
