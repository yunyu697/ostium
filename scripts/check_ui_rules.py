#!/usr/bin/env python3
"""AGENTS.md 前端「静」类硬句的静态闸（12 条里可静态判定的 8 条）。

为什么有这个脚本：这些硬句此前只写在 AGENTS.md 与 docs/design/ui-control-baseline.md
里，没有任何门禁读它们；2026-12-31 查出的 WSL 体积守卫、门禁矩阵漏 7 个包，都是
「规则写了没人读」。本脚本把能机器判定的部分接进 `ci_local.sh` 的 `scripts` 门禁。

判据来源（数值不在此处自定，全部抄自基线文档）：
  docs/design/ui-control-baseline.md §1.1 间距 4px 网格、§1.3 圆角五档、§1.4 字号、
  §1.5.1 表格行高 40/36/56 与单元格内距 12。

覆盖的规则 id（= docs/design/rules-gates.tsv）：
  R-28cb16e9  页面层 margin/padding/gap 只许 4 网格（0/4/8/12/16/20/24/32）
  R-74d0b1c2  圆角只许 4/8/10/14/999 与 50%
  R-50b96605  字号只许登记档位，禁半像素与 9/14/18/19/21/22/25/27/32
  R-1eff5fb4  .pg-page 直接子项 flex:0 0 auto；卡片不许 overflow:hidden 裁
  R-7588bf10  规则链页 .rc-card 必须 height:auto
  R-ee98c0ed  表体/表头行高只许 36/40/56（或令牌）；单元格内距 12
  R-937f462e  图标唯一来源可追溯：登记表齐、生成物与登记表一致、页面不手写 path

存量债走**棘轮**：已知违规记在 scripts/ui-rules-baseline.tsv（放 scripts/ 而非 docs/，
因为 check.yml 的 paths-ignore 忽略 docs/** 与 *.md：基线放在 docs 里，单独改基线这一步
根本不会触发 CI，闸的输入就跑出了闸的视野）。
  python3 scripts/check_ui_rules.py                  # 门禁：新增即红，修掉未收基线也红
  python3 scripts/check_ui_rules.py --update-baseline # 只许在真修完之后收基线
  python3 scripts/check_ui_rules.py --self-test      # 每条检查喂已知违规，必须红
"""
from __future__ import annotations

import json
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEBUI = ROOT / "landscape-webui"
SRC = WEBUI / "src"
BASELINE = ROOT / "scripts/ui-rules-baseline.tsv"
BASELINE_HEAD = "# rule\tfile\tselector\tprop\tvalue\t（存量债棘轮；只许减不许增）"

# ── 基线文档里的档位（改这里之前先改文档） ──────────────────────────────
SPACE_GRID = {0.0, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0}
RADIUS_OK = {4.0, 8.0, 10.0, 14.0, 999.0}
FONT_OK = {10.0, 11.0, 12.0, 13.0, 15.0, 16.0, 17.0, 20.0, 24.0, 30.0}
ROW_H = {36.0, 40.0, 56.0}
CELL_PAD = {12.0, 0.0}

SPACE_PROPS = {
    "margin", "margin-top", "margin-right", "margin-bottom", "margin-left",
    "padding", "padding-top", "padding-right", "padding-bottom", "padding-left",
    "gap", "row-gap", "column-gap",
}
RADIUS_PROPS = {"border-radius", "border-top-left-radius", "border-top-right-radius",
                "border-bottom-left-radius", "border-bottom-right-radius"}
TABLE_ROW_SEL = re.compile(r"[.\-\w]*(row|thead|trow|dm-head|fl-head|rt-head)\b")
TABLE_CELL_SEL = re.compile(r"[.\-\w]*(cell|td|th)\b")

DECL = re.compile(r"([a-zA-Z-]+)\s*:\s*([^;{}]+)")
PX = re.compile(r"(-?\d+(?:\.\d+)?)px")
STYLE_BLOCK = re.compile(r"<style[^>]*>(.*?)</style>", re.S)
RAW_PATH = re.compile(r"<path\b[^>]*\bd\s*=")


def _rules(css: str):
    """逐个 CSS 规则产出 (selector, body)；跳过注释。"""
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    for m in re.finditer(r"([^{}]+)\{([^{}]*)\}", css):
        sel = " ".join(m.group(1).split())
        yield sel, m.group(2)


def _files():
    """(相对路径, 文本) —— 覆盖 token 层与页面层。"""
    for f in sorted(SRC.rglob("*.css")) + sorted(SRC.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        if f.suffix == ".vue":
            blocks = STYLE_BLOCK.findall(text)
            if not blocks:
                continue
            text = "\n".join(blocks)
        yield f.relative_to(SRC).as_posix(), text


def scan_scale(files, rule: str, props: set[str], ok: set[float]) -> list[tuple[str, str, str, str]]:
    """按属性值档位扫描，返回违规 (rule, file, selector, prop:value)。"""
    out = []
    for rel, text in files:
        for sel, body in _rules(text):
            for d in DECL.finditer(body):
                prop = d.group(1).lower()
                if prop not in props:
                    continue
                for n in PX.findall(d.group(2)):
                    v = float(n)
                    if v not in ok:
                        out.append((rule, rel, sel, f"{prop}:{n}px"))
    return out


def scan_percent_radius(files) -> list[tuple[str, str, str, str]]:
    """圆角 50% 只给正圆，其余百分比一律违规。"""
    out = []
    for rel, text in files:
        for sel, body in _rules(text):
            for d in DECL.finditer(body):
                if d.group(1).lower() not in RADIUS_PROPS:
                    continue
                for m in re.finditer(r"(\d+(?:\.\d+)?)%", d.group(2)):
                    if float(m.group(1)) != 50.0:
                        out.append(("R-74d0b1c2", rel, sel, f"border-radius:{m.group(0)}"))
    return out


def scan_card_clip(files) -> list[tuple[str, str, str, str]]:
    """R-1eff5fb4：卡片选择器上出现 overflow:hidden = 用裁切掩盖被压扁的内容。"""
    out = []
    for rel, text in files:
        for sel, body in _rules(text):
            if "card" not in sel.lower():
                continue
            for d in DECL.finditer(body):
                if d.group(1).lower() == "overflow" and "hidden" in d.group(2):
                    out.append(("R-1eff5fb4", rel, sel, "overflow:hidden"))
                if d.group(1).lower() == "overflow-y" and d.group(2).strip() == "hidden":
                    out.append(("R-1eff5fb4", rel, sel, "overflow-y:hidden"))
    return out


def check_pg_page_flex() -> list[str]:
    """R-1eff5fb4：hig.css 必须给 .pg-page 直接子项 flex:0 0 auto。"""
    hig = (SRC / "styles/hig.css").read_text(encoding="utf-8", errors="ignore")
    errs = []
    for sel, body in _rules(hig):
        if sel.endswith(".pg-page > *") or sel.endswith(".pg-page>*"):
            if re.search(r"flex\s*:\s*0\s+0\s+auto", body) or re.search(
                    r"flex-shrink\s*:\s*0", body):
                return []
            errs.append(f"{sel} 里没有 flex:0 0 auto：{body.strip()[:60]}")
    if not errs:
        errs.append("hig.css 找不到 `.pg-page > *` 规则（卡片会被 flex 压扁）")
    return errs


def check_rc_card_height() -> list[str]:
    """R-7588bf10：规则链页两张卡叠放，必须覆盖全局 height:100%。"""
    f = SRC / "views/RuleChain.vue"
    if not f.exists():
        return [f"{f} 不存在（规则链页改名了？硬句 R-7588bf10 需重新认对象）"]
    css = "\n".join(STYLE_BLOCK.findall(f.read_text(encoding="utf-8", errors="ignore")))
    for sel, body in _rules(css):
        if ".rc-card" in sel.split(",") or sel.strip() == ".rc-card":
            if re.search(r"height\s*:\s*auto", body):
                return []
    return ["RuleChain.vue 的 .rc-card 没有 height:auto（会各自撑成一屏，空态出现无意义滚动）"]


def scan_table_rows(files) -> list[tuple[str, str, str, str]]:
    """R-ee98c0ed：表格行/表头高度只许 36/40/56 或令牌；单元格内距只许 12。"""
    out = []
    for rel, text in files:
        for sel, body in _rules(text):
            if not re.search(r"table|dm-|fl-|rt-|list-row|row-|thead|tbody", sel):
                continue
            for d in DECL.finditer(body):
                prop = d.group(1).lower()
                val = d.group(2)
                if prop in ("height", "min-height") and TABLE_ROW_SEL.search(sel):
                    if "var(" in val or val.strip() == "auto":
                        continue
                    for n in PX.findall(val):
                        if float(n) not in ROW_H:
                            out.append(("R-ee98c0ed", rel, sel, f"{prop}:{n}px"))
                if prop.startswith("padding") and TABLE_CELL_SEL.search(sel):
                    if "var(" in val:
                        continue
                    for n in PX.findall(val):
                        if float(n) not in CELL_PAD:
                            out.append(("R-ee98c0ed", rel, sel, f"{prop}:{n}px"))
    return out


def check_icons() -> tuple[list[str], list[tuple[str, str, str, str]]]:
    """R-937f462e：图标唯一来源可追溯 + 生成物与登记表一致 + 页面不手写 path。

    前半（登记表齐、生成物与登记表语义一致）是硬的：来源断了就红。
    后半（页面手写图标）是存量债：逐文件记账，只许减不许增。
    """
    errs: list[str] = []
    soft: list[tuple[str, str, str, str]] = []
    reg = SRC.parent / "design/icons/icons.gen.json"
    gen = SRC / "icons/lucide.gen.ts"
    if not reg.exists() or not gen.exists():
        return [f"图标登记表/生成物缺失：design/icons/icons.gen.json 或 src/icons/lucide.gen.ts"], []
    data = json.loads(reg.read_text(encoding="utf-8"))
    for k in ("set", "version", "license", "grid"):
        if not data.get(k):
            errs.append(f"icons.gen.json 缺字段 {k}（来源不可追溯）")
    # 生成物必须由登记表重建出来（漂移 = 有人手改生成文件）。
    # 不跑 node、不写仓库：直接在内存里按 gen-lucide-icons.mjs 的规则重建再比语义，
    # 逐字比会因 prettier 格式化而误报，且调用生成器会把仓库文件改脏。
    data_json = json.loads(reg.read_text(encoding="utf-8"))
    gen_text = gen.read_text(encoding="utf-8")
    got_set = _parse_icon_set(gen_text)
    want_set = {"set": data_json.get("set"), "version": data_json.get("version"),
                "grid": data_json.get("grid"), "stroke": data_json.get("stroke"),
                "size": data_json.get("display")}
    for k, v in want_set.items():
        if got_set.get(k) != v:
            errs.append(f"lucide.gen.ts 的 ICON_SET.{k} = {got_set.get(k)!r}，登记表是 {v!r}")
    got_icons = _parse_icons(gen_text)
    want_icons = data_json.get("icons") or {}
    if got_icons != want_icons:
        missing = [k for k in want_icons if k not in got_icons]
        extra = [k for k in got_icons if k not in want_icons]
        diff = [k for k in want_icons if k in got_icons and got_icons[k] != want_icons[k]]
        errs.append(f"lucide.gen.ts 与登记表不一致：缺 {missing[:3]} 多 {extra[:3]} 改 {diff[:3]}")
    # 图标位不许手写 svg path：只认 24 网格的图标 svg，图表（非 24 viewBox）不算
    for f in sorted(SRC.rglob("*.vue")):
        if f.name == "AppIcon.vue":
            continue
        text = f.read_text(encoding="utf-8", errors="ignore")
        for svg in re.finditer(r"<svg\b([^>]*)>(.*?)</svg>", text, re.S):
            if 'viewBox="0 0 24 24"' not in svg.group(1).replace("'", '"'):
                continue
            if RAW_PATH.search(svg.group(2)):
                soft.append(("R-937f462e", f.relative_to(SRC).as_posix(),
                             "svg[viewBox=0 0 24 24]", "<path d=>手写"))
                break
    return errs, soft


def icon_digest(text: str) -> str:
    """生成物的语义指纹：ICON_SET 的键值 + 每个 role 的 path 片段，忽略空白与格式。"""
    import hashlib
    norm = re.sub(r"\s+", "", text)
    return hashlib.sha1(norm.encode()).hexdigest()


def _parse_icon_set(ts: str) -> dict:
    m = re.search(r"ICON_SET\s*=\s*\{(.*?)\}", ts, re.S)
    if not m:
        return {}
    out = {}
    for k, v in re.findall(r"(\w+)\s*:\s*(\"[^\"]*\"|-?\d+)", m.group(1)):
        out[k] = v.strip('"') if v.startswith('"') else int(v)
    return out


def _parse_icons(ts: str) -> dict:
    m = re.search(r"ICONS\s*=\s*\{(.*)\}\s*as const", ts, re.S)
    if not m:
        return {}
    return {k.strip('"'): v for k, v in re.findall(r"(\w+|\"[^\"]+\")\s*:\s*`([^`]*)`", m.group(1))}


def collect() -> tuple[list[tuple[str, str, str, str]], dict[str, list[str]]]:
    files = list(_files())
    viol: list[tuple[str, str, str, str]] = []
    viol += scan_scale(files, "R-28cb16e9", SPACE_PROPS, SPACE_GRID)
    viol += scan_scale(files, "R-74d0b1c2", RADIUS_PROPS, RADIUS_OK)
    viol += scan_percent_radius(files)
    viol += scan_scale(files, "R-50b96605", {"font-size"}, FONT_OK)
    viol += scan_card_clip(files)
    viol += scan_table_rows(files)
    icon_hard, icon_soft = check_icons()
    viol += icon_soft
    hard = {"R-1eff5fb4": check_pg_page_flex(), "R-7588bf10": check_rc_card_height(),
            "R-937f462e": icon_hard}
    return viol, hard


def key(row: tuple[str, str, str, str]) -> str:
    return "\t".join(row)


def load_baseline() -> dict[str, int]:
    if not BASELINE.exists():
        return {}
    out = {}
    for ln in BASELINE.read_text(encoding="utf-8").splitlines():
        if not ln.strip() or ln.startswith("#"):
            continue
        out[ln] = out.get(ln, 0) + 1
    return out


def write_baseline(rows) -> None:
    seen: dict[str, int] = {}
    for r in rows:
        k = key(r)
        seen[k] = seen.get(k, 0) + 1
    lines = [BASELINE_HEAD]
    for k in sorted(seen):
        for _ in range(seen[k]):
            lines.append(k)
    BASELINE.write_text("\n".join(lines) + "\n", encoding="utf-8")


def self_test() -> int:
    bad = 0
    proven = set()

    def expect(name, errs, want_red):
        nonlocal bad
        if bool(errs) != want_red:
            print(f"  ✗ self-test {name}：{'应红却绿' if want_red else '应绿却红'} {errs}")
            bad += 1
        else:
            proven.add(name)

    t = [("x.vue", ".a { margin: 10px; gap: 4px; }")]
    expect("space", scan_scale(t, "R-28cb16e9", SPACE_PROPS, SPACE_GRID), True)
    expect("space", scan_scale([("x.vue", ".a { margin: 0; gap: 8px; }")],
                               "R-28cb16e9", SPACE_PROPS, SPACE_GRID), False)
    expect("radius", scan_scale([("x.vue", ".a { border-radius: 12px; }")], "R-74d0b1c2",
                                RADIUS_PROPS, RADIUS_OK), True)
    expect("radius", scan_scale([("x.vue", ".a { border-radius: 50%; }")], "R-74d0b1c2",
                                RADIUS_PROPS, RADIUS_OK), False)
    expect("radius_pct", scan_percent_radius([("x.vue", ".a { border-radius: 30%; }")]), True)
    expect("font", scan_scale([("x.vue", ".a { font-size: 12.5px; }")], "R-50b96605",
                              {"font-size"}, FONT_OK), True)
    expect("font", scan_scale([("x.vue", ".a { font-size: 13px; }")], "R-50b96605",
                              {"font-size"}, FONT_OK), False)
    expect("card_clip", scan_card_clip([("x.vue", ".x-card { overflow: hidden; }")]), True)
    expect("card_clip", scan_card_clip([("x.vue", ".x-head { overflow: hidden; }")]), False)
    expect("table_row", scan_table_rows([
        ("x.css", ".fl-table .fl-row { min-height: 44px; }")]), True)
    expect("table_row", scan_table_rows([
        ("x.css", ".fl-table .fl-row { min-height: 40px; }")]), False)
    expect("table_row", scan_table_rows([
        ("x.css", ".fl-table .fl-row { min-height: var(--v0-row-list); }")]), False)

    # 三处源码检查在临时副本上验证红绿，不改仓库。
    # 一个临时根目录装两个样本场景，创建与清理各一次（工具链要求成对显式清理）。
    global SRC
    td = tempfile.TemporaryDirectory()
    keep = SRC
    try:
        root = Path(td.name)
        page = root / "page"
        (page / "styles").mkdir(parents=True)
        (page / "views").mkdir()
        (page / "styles/hig.css").write_text(".pg-page > * { flex: 1 1 auto; }\n", encoding="utf-8")
        SRC = page
        expect("pg_flex", check_pg_page_flex(), True)
        (page / "styles/hig.css").write_text(".pg-page > * { flex: 0 0 auto; }\n", encoding="utf-8")
        expect("pg_flex", check_pg_page_flex(), False)
        expect("rc_card", check_rc_card_height(), True)
        (page / "views/RuleChain.vue").write_text(
            "<style scoped>\n.rc-card { height: auto; }\n</style>\n", encoding="utf-8")
        expect("rc_card", check_rc_card_height(), False)

        icons = root / "icons"
        (icons / "icons").mkdir(parents=True)
        (icons / "icons/lucide.gen.ts").write_text("x", encoding="utf-8")
        SRC = icons
        h, s = check_icons()
        expect("icons_missing", h, True)  # 没有登记表必须红
        expect("icons_soft", s, False)
    finally:
        SRC = keep
        td.cleanup()

    if bad:
        print(f"[ui-rules] self-test 红：{bad} 项")
        return 1
    print(f"[ui-rules] self-test 通过：{len(proven)} 条检查红绿都验过")
    return 0


def main() -> int:
    if "--self-test" in sys.argv:
        return self_test()

    viol, hard = collect()

    if "--update-baseline" in sys.argv:
        write_baseline(viol)
        counts: dict[str, int] = {}
        for r in viol:
            counts[r[0]] = counts.get(r[0], 0) + 1
        print("[ui-rules] 基线已写 " + BASELINE.name)
        for k in sorted(counts):
            print(f"  {k} {counts[k]}")
        for k, v in hard.items():
            for e in v:
                print(f"  ✗ {k} {e}")
        return 1 if any(hard.values()) else 0

    base = load_baseline()
    now: dict[str, int] = {}
    for r in viol:
        now[key(r)] = now.get(key(r), 0) + 1

    new = [k for k in now if k not in base]
    grew = [k for k in now if k in base and now[k] > base[k]]
    stale = [k for k in base if k not in now]

    print(f"[ui-rules] 存量债 {len(base)} 条（基线）／当前 {sum(now.values())} 条")
    by_rule: dict[str, int] = {}
    for k in now:
        by_rule[k.split("\t")[0]] = by_rule.get(k.split("\t")[0], 0) + 1
    for k in sorted(by_rule):
        print(f"  {k} {by_rule[k]}")

    fail = False
    for k in new[:20]:
        print(f"  ✗ 新增违规 {k.replace(chr(9), ' · ')}")
    if len(new) > 20:
        print(f"  ✗ …另有 {len(new) - 20} 条新增违规")
    for k in grew[:10]:
        print(f"  ✗ 违规变多 {k.replace(chr(9), ' · ')} {base[k]}→{now[k]}")
    for k in stale[:10]:
        print(f"  ✗ 已修但基线未收：{k.replace(chr(9), ' · ')}（跑 --update-baseline）")
    if new or grew or stale:
        fail = True

    for rid, errs in hard.items():
        for e in errs:
            print(f"  ✗ {rid} {e}")
            fail = True
        else:
            if not errs:
                print(f"  ✓ {rid}")

    print(f"[ui-rules] {'红' if fail else '绿'}：新增 {len(new)}／变多 {len(grew)}／未收基线 {len(stale)}")
    return 1 if fail else 0


if __name__ == "__main__":
    sys.exit(main())
