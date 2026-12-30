#!/usr/bin/env python3
"""可空语义必须写在 API 结构上：R3 的 §2.1 逐字段查。

为什么需要这一层：前端之所以敢写 `x ?? 0`，是因为契约没告诉它 `null` 是什么意思。
R3-F6 把「尚未探测 / 还没出过样本 / 读数拿不到 / 仅在跑」这些语义写进后端结构的字段文档，
utoipa 会把字段文档原样带进 OpenAPI（组件与内联两条路径都会带）。可是删掉一行 `///`
不会有任何门禁变红——所以在这里把「哪些字段必须带可空语义」钉成一张表。

判据（每条都写明会错在哪）：
- 结构必须存在且字段必须是 `Option<...>`：字段改名、去掉可空、结构改名都算前提变了，
  直接红，逼着人来改这张表，不允许静默跳过。会错在：拿 `pub struct` 当唯一标识，
  同文件里两个同名结构是不可能的，但**跨文件**同名会，所以表里带文件路径。
- 字段上方必须有 `///` 文档（中间夹 `#[serde(...)]` / `#[schema(...)]` 属性也算到），
  会错在：文档写在结构上而不是字段上——结构级文档说不清「这一格 null 是什么」，
  不算数；这层只查有没有，语义对不对由 §2.1 与审核记录管。
- 只查 `Option<...>` 的字段：非可空字段写不写文档不影响「null 怎么读」这条判据。

用法：
    python3 scripts/check_nullable_docs.py --self-test    # 回放四种故障，证明会红
    python3 scripts/check_nullable_docs.py                # 门禁用

对应关系（审核 §2.1 的结构名 → 代码里的真身）：
    WanFailoverLinkView / WanFailoverSnapshot   → 同名
    WanQualitySample / WanQualityTargetView / WanQualitySnapshot → 同名
    SafeModeStatus                             → 同名（会话字段在 SafeModeSession 上）
    `DnsStatus`                                → 拆成 FlowDnsStatus（tcp/doh/last_error）
                                                  与 DnsServiceStatus（advertised_doh）
    `CaptureSnapshot.ended_at`                  → 真身在 CaptureMeta（CaptureSnapshot 只装集合）
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

TARGETS = [
    ("landscape-webserver/src/system/wan_failover.rs", "WanFailoverLinkView", [
        "healthy", "loss_pct", "rtt_avg_ms", "jitter_ms", "last_probe_ts", "last_error",
    ]),
    ("landscape-webserver/src/system/wan_failover.rs", "WanFailoverSnapshot", [
        "primary_link_id", "active_link_id", "state_since", "last_switch_ts",
        "last_switch_reason", "active_sessions",
    ]),
    ("landscape-webserver/src/system/wan_quality.rs", "WanQualitySample", [
        "rtt_avg_ms", "rtt_min_ms", "rtt_max_ms", "jitter_ms",
    ]),
    ("landscape-webserver/src/system/wan_quality.rs", "WanQualityTargetView", [
        "latest", "last_error",
    ]),
    ("landscape-webserver/src/system/wan_quality.rs", "WanQualitySnapshot", ["updated_at"]),
    ("landscape-webserver/src/system/safe_mode.rs", "SafeModeStatus", ["session", "outcome"]),
    ("landscape-webserver/src/system/safe_mode.rs", "SafeModeSession", [
        "applied_revision", "backup_revision",
    ]),
    ("landscape-common/src/dns/status.rs", "FlowDnsStatus", [
        "tcp_error", "doh_error", "last_error",
    ]),
    ("landscape-common/src/dns/status.rs", "DnsServiceStatus", ["advertised_doh"]),
    ("landscape-webserver/src/system/capture.rs", "CaptureMeta", ["ended_at"]),
]

STRUCT_START = re.compile(r"^pub struct (\w+)")
FIELD_RE = re.compile(r"^\s+pub (\w+): (.+)$")


def struct_body(lines: list[str], name: str) -> tuple[int, int] | None:
    for i, line in enumerate(lines):
        m = STRUCT_START.match(line)
        if m and m.group(1) == name:
            for j in range(i + 1, len(lines)):
                if lines[j].rstrip() == "}":
                    return i, j
            return None
    return None


def check_text(text: str, label: str, name: str, fields: list[str]) -> list[str]:
    """判一份源码文本；label 只用于报错前缀（真文件用文件名，自检用样例名）。"""
    errors: list[str] = []
    lines = text.split("\n")
    span = struct_body(lines, name)
    if span is None:
        return ["%s 里找不到 `pub struct %s`（改名或删了？这张表要跟着改）" % (label, name)]
    start, end = span
    body = lines[start + 1:end]
    seen = {}
    for offset, line in enumerate(body):
        m = FIELD_RE.match(line)
        if m:
            seen[m.group(1)] = (start + 1 + offset, m.group(2).strip())
    for field in fields:
        if field not in seen:
            errors.append("%s: `%s` 里找不到字段 `%s`" % (label, name, field))
            continue
        idx, ty = seen[field]
        if not ty.startswith("Option<"):
            errors.append(
                "%s: %s.%s 不再是 Option（现在是 %s）——判据前提变了，请更新本表"
                % (label, name, field, ty[:40])
            )
            continue
        probe = idx - 1
        while probe > start and lines[probe].strip().startswith("#["):
            probe -= 1
        if not lines[probe].strip().startswith("///"):
            errors.append("%s: %s.%s 没有字段级 `///`（null 是什么意思没人写）" % (label, name, field))
    return errors


def check_file(path: Path, name: str, fields: list[str]) -> list[str]:
    if not path.exists():
        return ["%s 不存在" % path.name]
    return check_text(path.read_text(encoding="utf-8"), path.name, name, fields)


def run(root: Path) -> int:
    errors: list[str] = []
    checked = 0
    for rel, name, fields in TARGETS:
        found = check_file(root / rel, name, fields)
        checked += len(fields)
        errors.extend(found)
    if errors:
        print("\n".join("FAIL " + e for e in errors))
        print("§2.1 可空语义表：%d 个字段里 %d 处不合格" % (checked, len(errors)))
        return 1
    print("OK §2.1 可空语义：%d 个字段都有字段级 `///` 且仍是 Option" % checked)
    return 0


GOOD = """pub struct Demo {
    /// `null` = 还没探测。
    pub a: Option<f32>,
    /// `null` = 读数拿不到。
    #[serde(default)]
    pub b: Option<u32>,
    pub c: u32,
}
"""


def self_test() -> int:
    failures = 0
    cases = [
        ("正常样例不报错", GOOD, ["a", "b"], True),
        ("字段缺 ///", GOOD.replace("    /// `null` = 还没探测。\n", ""), ["a"], False),
        ("属性夹在中间也算有文档", GOOD, ["b"], True),
        ("字段改成非 Option", GOOD.replace("pub b: Option<u32>", "pub b: u32"), ["b"], False),
    ]
    for label, text, fields, want_green in cases:
        errs = check_text(text, "demo.rs", "Demo", fields)
        green = not errs
        if green is want_green:
            print("  %s ✓ %s" % ("绿" if green else "红", label))
        else:
            print("  ✗ %s（期望%s，实际 %s）" % (label, "绿" if want_green else "红", errs))
            failures += 1
    errs = check_text(GOOD, "demo.rs", "Nope", ["a"])
    if errs:
        print("  红 ✓ 结构改名/删掉会被抓")
    else:
        print("  ✗ 结构不存在却没报错")
        failures += 1
    return 1 if failures else 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--root", default=str(ROOT))
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    return run(Path(args.root))


if __name__ == "__main__":
    sys.exit(main())
