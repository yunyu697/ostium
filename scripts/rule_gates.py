#!/usr/bin/env python3
"""规则→闸 对照表体检（AGENTS.md 硬句 ↔ 可执行闸）。

为什么要它：AGENTS.md 里带「必须/禁止/一律/不得/不允许」的硬句有一百多条，
但哪些有闸、哪些只靠人记，此前没有任何一张表。2026-12-31 WSL 体积守卫就是
「规则写在文档里、闸是独立脚本、发布链从不调用」，vhdx 长到 174 GB 把宿主盘写爆。
本脚本把硬句逐条收进 docs/design/rules-gates.tsv，并保证：
  - 每一条硬句都必须入表（没入表 = 红）；
  - 标了「有闸」的，闸必须真实存在且被门禁/发布链接上（解析不到 = 红）；
  - 「无闸待补」「部分」逐条列出条数，不假装通过。

闸 token（gate 列，空格分隔，可多个）：
  gate:<ci_local run_gate 名>      该门禁存在（cargo test / 其它命令跑在 ci_local 里）
  script:<仓库相对路径>             脚本存在且被 ci_local / release_220 / pre-commit 调到
  fn:<release_220.sh 函数名>        该函数定义在发布脚本里
  test:<crate>:<测试函数名>          单测存在且该 crate 被某个 test-* 门禁真跑
                                    （cargo test -p <crate>）——「测」类硬句用它绑定到具体单测，
                                    名字对不上、包没进门禁都算解析不到（红）
  vitest:<相对 landscape-webui 的测试文件>:<用例标题，空格写 +>
                                    前端用例存在（it/test 字面量标题精确匹配）且 frontend-tests
                                    门禁跑了 `pnpm --filter landscape-webui run test`、package.json
                                    的 test 脚本是 vitest；文件名、标题对不上或未跑前端测试都红

状态：
  有闸      该条全部判据都有闸/测试
  部分      有闸覆盖了部分分句，未覆盖分句写在 note 里（不当作已覆盖）
  无闸待补  还没有闸
  人工      必须人判
  已废      规则已作废

用法：
  python3 scripts/rule_gates.py            # 体检（红 = exit 1）
  python3 scripts/rule_gates.py --init     # 把新出现的硬句以「无闸待补」追加进表
  python3 scripts/rule_gates.py --list     # 列出缺口（无闸待补 + 部分）
  python3 scripts/rule_gates.py --self-test # 喂已知违规给 test: 解析器，必须判红
"""
from __future__ import annotations

import hashlib
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AGENTS = ROOT / "AGENTS.md"
REGISTRY = ROOT / "docs/design/rules-gates.tsv"
CI_LOCAL = ROOT / "scripts/ci_local.sh"
RELEASE = ROOT / "scripts/release_220.sh"

HARD_RE = re.compile(r"必须|禁止|一律|不得|不允许")
STATES = ("有闸", "部分", "无闸待补", "已废", "人工")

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


def gates_in_ci(root: Path | None = None) -> set[str]:
    names = set()
    text = ((root or ROOT) / "scripts/ci_local.sh").read_text(encoding="utf-8")
    for m in re.finditer(r"^\s*run_gate\s+(\S+)", text, re.M):
        names.add(m.group(1))
    return names


def _gate_fn_bodies(ci_text: str):
    """逐个产出 (run_gate 名, 函数体)。按大括号配对取，单行 `fn() { ...; }` 也算。"""
    for m in re.finditer(r"^\s*run_gate\s+(\S+)\s+(\w+)", ci_text, re.M):
        name, fn = m.group(1), m.group(2)
        start = re.search(r"^%s\(\)\s*\{" % re.escape(fn), ci_text, re.M)
        if not start:
            continue
        i = ci_text.index("{", start.start())
        depth = 0
        for j in range(i, len(ci_text)):
            if ci_text[j] == "{":
                depth += 1
            elif ci_text[j] == "}":
                depth -= 1
                if depth == 0:
                    yield name, ci_text[i : j + 1]
                    break


def test_gated_crates(root: Path | None = None) -> set[str]:
    """被某个 test-* 门禁以 `cargo test ... -p <crate>` 真跑的包名集合。"""
    text = ((root or ROOT) / "scripts/ci_local.sh").read_text(encoding="utf-8")
    out: set[str] = set()
    for _name, body in _gate_fn_bodies(text):
        if "cargo test" not in body:
            continue
        out |= set(re.findall(r"-p\s+([A-Za-z0-9_/-]+)", body))
    return out


def _crate_dir(crate: str, root: Path) -> Path | None:
    """workspace 里包名 == crate 的成员目录（没有就 None）。"""
    cargo = root / "Cargo.toml"
    if not cargo.exists():
        return None
    m = re.search(r"members\s*=\s*\[(.*?)\]", cargo.read_text(encoding="utf-8"), re.S)
    if not m:
        return None
    for member in re.findall(r'"([^"]+)"', m.group(1)):
        ct = root / member / "Cargo.toml"
        if not ct.exists():
            continue
        nm = re.search(r'^\s*name\s*=\s*"([^"]+)"', ct.read_text(encoding="utf-8"), re.M)
        if nm and nm.group(1) == crate:
            return root / member
    return None


def _test_fn_exists(crate: str, fn_name: str, root: Path) -> bool:
    """crate 源码里存在 `#[test]` / `#[tokio::test...]` 标注的 fn <fn_name>。"""
    d = _crate_dir(crate, root)
    if d is None:
        return False
    pat = re.compile(r"\bfn\s+" + re.escape(fn_name) + r"\s*\(")
    attr = re.compile(r"^#\[(?:tokio::)?test\b")
    for f in list(d.rglob("*.rs")):
        if "target" in f.parts:
            continue
        lines = f.read_text(encoding="utf-8", errors="ignore").splitlines()
        for i, line in enumerate(lines):
            if not pat.search(line):
                continue
            for j in range(i - 1, max(-1, i - 6), -1):
                s = lines[j].strip()
                if attr.match(s):
                    return True
                if s.startswith(("fn ", "pub fn ", "async fn ", "pub async fn ")):
                    break
    return False


def frontend_tests_gated(root: Path) -> bool:
    """frontend-tests 门禁真跑 landscape-webui 的 vitest，且 package.json 的 test 脚本就是 vitest。"""
    text = ((root or ROOT) / "scripts/ci_local.sh").read_text(encoding="utf-8")
    gate_ok = False
    for name, body in _gate_fn_bodies(text):
        if name == "frontend-tests" and "pnpm" in body and "landscape-webui" in body and "run test" in body:
            gate_ok = True
            break
    if not gate_ok:
        return False
    pkg = (root or ROOT) / "landscape-webui/package.json"
    if not pkg.exists():
        return False
    import json

    try:
        scripts = json.loads(pkg.read_text(encoding="utf-8")).get("scripts", {})
    except ValueError:
        return False
    return "vitest" in str(scripts.get("test", ""))


def _vitest_case_exists(rel: str, title: str, root: Path) -> bool:
    """landscape-webui/<rel> 里存在写死标题为 title（令牌里空格写 +）的 it(...)/test(...) 用例。"""
    base = (root / "landscape-webui").resolve()
    try:
        f = (base / rel).resolve()
        f.relative_to(base)
    except (ValueError, OSError):
        return False
    if not f.is_file():
        return False
    pat = re.compile(r"\b(?:it|test)\(\s*(['\"`])" + re.escape(title.replace("+", " ")) + r"\1")
    return pat.search(f.read_text(encoding="utf-8", errors="ignore")) is not None


def resolve(tokens: str, root: Path | None = None) -> list[str]:
    """返回解析不到的词；空列表 = 全部可解析。"""
    root = root or ROOT
    bad = []
    ci = gates_in_ci(root)
    gated = test_gated_crates(root)
    for tok in tokens.split():
        kind, _, val = tok.partition(":")
        if kind == "gate":
            if val not in ci:
                bad.append(tok)
        elif kind == "script":
            if not (root / val).exists() or not referenced(Path(val).name):
                bad.append(tok)
        elif kind == "fn":
            if not fn_defined(val):
                bad.append(tok)
        elif kind == "test":
            crate, _, fn_name = val.partition(":")
            if not crate or not fn_name or crate not in gated or not _test_fn_exists(crate, fn_name, root):
                bad.append(tok)
        elif kind == "vitest":
            rel, _, title = val.partition(":")
            if (
                not rel
                or not title
                or not frontend_tests_gated(root)
                or not _vitest_case_exists(rel, title, root)
            ):
                bad.append(tok)
        else:
            bad.append(tok)
    return bad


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


# ── 「test:」令牌自测：喂已知违规必须判红 ──────────────────────────────
def self_test() -> int:
    bad = 0
    proven: list[str] = []

    def expect(name: str, errs: list[str], want_red: bool) -> None:
        nonlocal bad
        if bool(errs) != want_red:
            print(f"  ✗ self-test {name}：{'应红却绿' if want_red else '应绿却红'} {errs}")
            bad += 1
        elif name not in proven:
            proven.append(name)

    td = tempfile.TemporaryDirectory()
    try:
        r = Path(td.name)
        (r / "scripts").mkdir(parents=True)
        (r / "scripts/ci_local.sh").write_text(
            "run_gate test-fake test_fake\n"
            "\n"
            "test_fake() { cargo test --locked -p fake-crate --lib; }\n"
            "\n"
            "run_gate test-other test_other\n"
            "\n"
            "test_other() {\n    cargo test --locked -p other-crate\n}\n"
            "\n"
            "run_gate frontend-tests frontend_tests\n"
            "\n"
            "frontend_tests() {\n    pnpm --filter landscape-webui run test;\n}\n",
            encoding="utf-8",
        )
        (r / "landscape-webui/src/lib").mkdir(parents=True)
        (r / "landscape-webui/package.json").write_text(
            '{"scripts": {"test": "vitest run"}}\n', encoding="utf-8")
        (r / "landscape-webui/src/lib/a.test.ts").write_text(
            'describe("a", () => {\n  it("works case", () => {});\n});\n', encoding="utf-8")
        for member, pkg in (("crates/fake", "fake-crate"), ("crates/other", "other-crate")):
            (r / member / "src").mkdir(parents=True)
            (r / member / "Cargo.toml").write_text(
                f'[package]\nname = "{pkg}"\nversion = "0.1.0"\n', encoding="utf-8")
        (r / "Cargo.toml").write_text(
            '[workspace]\nmembers = ["crates/fake", "crates/other"]\n', encoding="utf-8")
        (r / "crates/fake/src/lib.rs").write_text(
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn exists_test() {}\n"
            "    #[tokio::test]\n    async fn async_exists() {}\n"
            "    fn not_a_test() {}\n}\n",
            encoding="utf-8",
        )
        (r / "crates/other/src/lib.rs").write_text(
            "#[test]\nfn other_test() {}\n", encoding="utf-8")

        expect("test_ok", resolve("test:fake-crate:exists_test", r), False)
        expect("test_ok", resolve("test:fake-crate:async_exists", r), False)
        expect("test_ok", resolve("test:other-crate:other_test", r), False)
        # 测试函数不存在 → 红
        expect("test_missing_fn", resolve("test:fake-crate:missing_test", r), True)
        # 存在同名 fn 但没有 #[test] 标注 → 红（不能拿普通函数冒充测试）
        expect("test_not_annotated", resolve("test:fake-crate:not_a_test", r), True)
        # 包名写错 / 没进门禁 → 红
        expect("test_unknown_crate", resolve("test:no-such:crate_test", r), True)
        expect("test_token_malformed", resolve("test:landscape-webserver", r), True)
        # vitest：用例标题存在且前端门禁在跑 → 绿
        expect("vitest_ok", resolve("vitest:src/lib/a.test.ts:works+case", r), False)
        expect("vitest_missing_title", resolve("vitest:src/lib/a.test.ts:no+such+case", r), True)
        expect("vitest_missing_file", resolve("vitest:src/lib/none.test.ts:works+case", r), True)
        expect("vitest_path_escape", resolve("vitest:../escape.test.ts:works+case", r), True)
        expect("vitest_token_malformed", resolve("vitest:src/lib/a.test.ts", r), True)
        # frontend-tests 没接线时同一令牌必须判红
        ci = r / "scripts/ci_local.sh"
        ci.write_text(ci.read_text(encoding="utf-8").replace("run_gate frontend-tests frontend_tests\n", ""),
                      encoding="utf-8")
        expect("vitest_ungated", resolve("vitest:src/lib/a.test.ts:works+case", r), True)
        # 非 test: 词本身不认识 → 红
        expect("unknown_kind", resolve("whatever:foo", r), True)
    finally:
        td.cleanup()

    if bad:
        print(f"[rule-gates] self-test 红：{bad} 项")
        return 1
    print(f"[rule-gates] self-test 通过：{len(proven)} 条检查红绿都验过")
    return 0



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
    with open(REGISTRY, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")


def write_md(lines: list[tuple[int, str]], rows: dict[str, dict[str, str]]) -> None:
    md = ROOT / "docs/design/rules-gates.md"
    out = [
        "# AGENTS.md 硬句 → 闸 对照表",
        "",
        "> 由 `python3 scripts/rule_gates.py --md` 从 `rules-gates.tsv` 与 AGENTS.md 生成，别手改。",
        "> 状态：有闸（全部判据都有闸/测试，可解析）/ 部分（部分分句有闸，未覆盖写在 note）/ 无闸待补（缺口）/ 人工（必须人判）/ 已废。",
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
    with open(md, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print(f"[rule-gates] 写入 {md.relative_to(ROOT)}（{len(lines)} 行）")


def main() -> int:
    args = set(sys.argv[1:])
    if "--self-test" in args:
        return self_test()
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
        if v["state"] in ("有闸", "部分"):
            bad = resolve(v["gate"])
            if bad:
                errs.append(f"{v['state']}但解析不到：{r} → {' '.join(bad)}")
        if v["state"] in ("无闸待补", "部分"):
            gaps.append((ln, r, v["state"], line[:70]))

    print("[rule-gates] 硬句 %d 条：有闸 %d / 部分 %d / 无闸待补 %d / 人工 %d / 已废 %d"
          % (len(lines), counts["有闸"], counts["部分"], counts["无闸待补"],
             counts["人工"], counts["已废"]))
    if "--list" in args:
        for ln, r, st, t in gaps:
            print(f"  AGENTS.md:{ln}  {r}  [{st}]  {t}")
    for e in errs:
        print("  ✗ " + e)
    if errs:
        print("[rule-gates] 红：%d 项，先 --init 入表或修 gate 引用" % len(errs))
        return 1
    print("[rule-gates] 表结构通过（无闸待补 %d + 部分 %d 都是待办缺口，不等于已覆盖）"
          % (counts["无闸待补"], counts["部分"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
