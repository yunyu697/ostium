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


# ── R-0b6f2d53：按钮几何只认主题层 Button 组件，页面不得写死第二套 ──────────
NBTN_TAG = re.compile(r"<n-button\b[^>]*>", re.S)
BTN_GEOM_PROPS = {"height", "min-height", "border-radius", "font-size",
                  "padding", "padding-inline", "padding-left", "padding-right"}
CSS_CLASS_TOK = re.compile(r"\.([A-Za-z_][\w-]*)")


def nbutton_classes() -> set[str]:
    """挂在 <n-button> 上的自定义类名（静态 class 与 :class 字面量）。"""
    out: set[str] = set()
    for f in sorted(SRC.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        for tag in NBTN_TAG.findall(text):
            m = re.search(r'(?:^|\s)class="([^"]*)"', tag)
            if m:
                out.update(m.group(1).split())
            for d in re.finditer(r'(?:^|\s):class="([^"]*)"', tag):
                out.update(re.findall(r"['\"]([A-Za-z_][\w-]*)['\"]", d.group(1)))
    return out


def scan_button_geometry(files, btn_classes: set[str]) -> list[tuple[str, str, str, str]]:
    """R-0b6f2d53：.vue 样式给 n-button（含挂在其上的自定义类）写死几何 = 第二套按钮。

    styles/*.css 是主题层（Button 组件的单一来源），不在此列。
    """
    targets = {"n-button"} | set(btn_classes)
    out = []
    for rel, text in files:
        if not rel.endswith(".vue"):
            continue
        for sel, body in _rules(text):
            if not (set(CSS_CLASS_TOK.findall(sel)) & targets):
                continue
            for d in DECL.finditer(body):
                prop = d.group(1).lower()
                if prop in BTN_GEOM_PROPS:
                    out.append(("R-0b6f2d53", rel, sel, f"{prop}:{d.group(2).strip()}"))
    return out


# ── R-f9091e00：`text` 型危险按钮只用于表格行内，不得进页头/状态卡 ──────────
TAG_TOKEN = re.compile(r"<(/?)([a-zA-Z][\w-]*)")
# 表格宿主：Naive 表、原生行、以及仓内两套行表薄壳（ListTable / ResponsiveDataTable）
TABLE_HOSTS = ("n-data-table", "tr", "tbody", "td", "ListTable", "ResponsiveDataTable")
TABLE_HOST_RE = re.compile(r"<(" + "|".join(TABLE_HOSTS) + r")\b")
ATTR_RE = re.compile(r"([@:]?[a-zA-Z_][\w:.-]*)(?:\s*=\s*(\"[^\"]*\"|'[^']*'|[^\s>]+))?")
# 仓内模板混用 PascalCase 的 <NButton> 与 kebab 的 <n-button>，两种都必须进判据。
NBUTTON_RE = re.compile(r"<(?:n-button|NButton)\b[^>]*>", re.S)


def _tag_end(text: str, i: int) -> int:
    """i 指向 '<'，返回该开标签 '>' 的下标（跳过引号里的 '>'）。"""
    quote = None
    j = i
    while j < len(text):
        c = text[j]
        if quote:
            if c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif c == ">":
            return j
        j += 1
    return -1


def _block_span(text: str, start: int, tag: str):
    """从 start 处的 <tag 起按同名标签配平，返回 [start, end)；不闭合返回 None。"""
    depth = 0
    i = start
    while i < len(text):
        m = TAG_TOKEN.match(text, i)
        if not m:
            i += 1
            continue
        closing, name = m.group(1), m.group(2)
        e = _tag_end(text, i)
        if e < 0:
            return None
        if name == tag:
            if closing:
                depth -= 1
                if depth == 0:
                    return (start, e + 1)
            elif text[e - 1] != "/":
                depth += 1
        i = e + 1
    return None


def _attrs(tag: str, name: str | None = None) -> dict[str, str | None]:
    """拆开 <n-button ...>/<NButton ...> 的属性名→值（去引号；裸属性记 None）。"""
    if name is None:
        tag_name = re.match(r"<([A-Za-z][\w-]*)", tag)
        name = tag_name.group(1) if tag_name else "n-button"
    body = tag[len(name) + 1:]
    body = body[: body.rfind(">")]
    out: dict[str, str | None] = {}
    for m in ATTR_RE.finditer(body):
        key = m.group(1)
        val = m.group(2)
        if val is not None:
            val = val.strip()
            if len(val) >= 2 and val[0] in "\"'" and val[-1] == val[0]:
                val = val[1:-1]
        out[key] = val
    return out


def text_danger_errors() -> list[str]:
    """R-f9091e00：`text` 型危险按钮（text + type=error/warning）必须在表格行内。"""
    errs: list[str] = []
    for f in sorted(SRC.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        if "n-button" not in text and "NButton" not in text:
            continue
        spans = None
        for m in NBUTTON_RE.finditer(text):
            a = _attrs(m.group(0))
            is_text = (("text" in a and a["text"] in (None, "", "true"))
                       or (":text" in a and a[":text"] == "true"))
            tval = (a.get("type") or "") + " " + (a.get(":type") or "")
            if not (is_text and re.search(r"\b(error|warning)\b", tval)):
                continue
            if spans is None:
                spans = [sp for sp in (_block_span(text, tm.start(), tm.group(1))
                                       for tm in TABLE_HOST_RE.finditer(text))
                         if sp]
            if any(s <= m.start() < e for s, e in spans):
                continue
            line = text.count("\n", 0, m.start()) + 1
            errs.append(f"{f.relative_to(SRC).as_posix()}:{line} text 型危险按钮出现在表格行之外"
                        "（页头/状态卡改用描边危险按钮）")
    return errs


PG_HEAD_TAG = re.compile(r'<([a-zA-Z][\w-]*)\b[^>]*class="[^"]*\bpg-head\b[^"]*"')
STATUS_CARD_TAG = re.compile(r'<([a-zA-Z][\w-]*)\b[^>]*class="([^"]*)"')
STATUS_CSS_SEL = re.compile(r"\.(?:[\w-]+-)?status(?:-actions)?\b")
SIZE_OFF = re.compile(r"\b(mini|tiny|small|large|huge)\b")


def check_pg_head_buttons(files=None) -> list[str]:
    """R-f9091e00 后半：页头与状态卡动作按钮统一 32 高点击区。

    ① 模板：`.pg-head` 与状态卡（`.pg-card` 且类名以 `-status` 结尾）里的
       `n-button`/`NButton` 不许显式 size=mini/tiny/small/large/huge
       （medium 缺省即 32）；`text` 型文字链（返回链）豁免。
    ② 样式：页头（含 `.pg-head`）或状态卡（含 `.xxx-status`/`.xxx-status-actions`）
       的 `n-button` 选择器 height/min-height 必须 32 或令牌。
    """
    errs: list[str] = []
    for f in sorted(SRC.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        if "pg-head" not in text and "pg-card" not in text:
            continue
        blocks: list[tuple[int, int, str]] = []
        for m in PG_HEAD_TAG.finditer(text):
            sp = _block_span(text, m.start(), m.group(1))
            if sp:
                blocks.append((sp[0], sp[1], "页头"))
        if "pg-card" in text:
            for m in STATUS_CARD_TAG.finditer(text):
                classes = m.group(2).split()
                if "pg-card" not in classes:
                    continue
                if not any(c == "status" or c.endswith("-status") for c in classes):
                    continue
                sp = _block_span(text, m.start(), m.group(1))
                if sp:
                    blocks.append((sp[0], sp[1], "状态卡"))
        seen: set[tuple[int, str]] = set()
        for start, end, where in blocks:
            for bm in NBUTTON_RE.finditer(text[start:end]):
                a = _attrs(bm.group(0))
                if "text" in a or (a.get(":text") or "") == "true":
                    continue
                size = (a.get("size") or "") + " " + (a.get(":size") or "")
                if SIZE_OFF.search(size):
                    pos = start + bm.start()
                    if (pos, where) in seen:
                        continue
                    seen.add((pos, where))
                    line = text.count("\n", 0, pos) + 1
                    label = "页头" if where == "页头" else "状态卡"
                    errs.append(f"{f.relative_to(SRC).as_posix()}:{line} {label}动作按钮写了 "
                                f"{size.strip()!r}（28/20/36 高），{label}要 32 高点击区")
    for rel, text in (files if files is not None else _files()):
        for sel, body in _rules(text):
            if "n-button" not in sel:
                continue
            is_head = ".pg-head" in sel
            is_status = bool(STATUS_CSS_SEL.search(sel))
            if not (is_head or is_status):
                continue
            for d in DECL.finditer(body):
                prop = d.group(1).lower()
                if prop not in ("height", "min-height"):
                    continue
                val = d.group(2)
                if "var(" in val:
                    continue
                for n in PX.findall(val):
                    if float(n) != 32.0:
                        where = "页头" if is_head else "状态卡"
                        errs.append(f"{rel} · {sel} · {prop}:{n}px（{where}按钮须 32 高）")
    return errs


# ── R-1b04da42：同一区域的按钮统一「有轮廓」或「统一无轮廓」，不得混排 ──────
REGION_TAG = re.compile(
    r'<([a-zA-Z][\w-]*)\b[^>]*class="[^"]*\b([\w-]*(?:actions|tools|btn-group|acts|ops|btns)[\w-]*)\b')
BORDERLESS_KINDS = {"text", "quaternary", "tertiary"}  # 无边框：纯文字 / 幽灵 / 浅底无框
FILL_KINDS = ("primary", "error", "warning", "info", "success")


def button_kind(a: dict) -> str:
    """按变体分类：text/quaternary/tertiary 为无轮廓，default/secondary 与实心类型为有轮廓。"""
    if "text" in a or (a.get(":text") or "") == "true":
        return "text"
    for k in ("quaternary", "tertiary", "secondary"):
        if k in a or (a.get(":" + k) or "") == "true":
            return k
    tval = (a.get("type") or "") + " " + (a.get(":type") or "")
    for k in FILL_KINDS:
        if k in tval:
            return k
    return "default"


def scan_button_outline_mix() -> list[tuple[str, str, str, str]]:
    """R-1b04da42：动作区（class 含 actions/tools/btn-group/acts/ops/btns）里同时出现有轮廓与无轮廓按钮即记一条。

    口径：text/quaternary/tertiary = 无轮廓；default/secondary = 有轮廓；
    实心档（primary/error/warning/info/success）是主按钮一档，单独存在、不参与比较。
    """
    out = []
    for f in sorted(SRC.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        if "n-button" not in text:
            continue
        for m in REGION_TAG.finditer(text):
            sp = _block_span(text, m.start(), m.group(1))
            if not sp:
                continue
            kinds = [button_kind(_attrs(b.group(0)))
                     for b in re.finditer(r"<n-button\b[^>]*>", text[sp[0]:sp[1]], re.S)]
            sec = [k for k in kinds if k not in FILL_KINDS]
            less = sorted({k for k in sec if k in BORDERLESS_KINDS})
            bd = sorted({k for k in sec if k not in BORDERLESS_KINDS})
            if less and bd:
                out.append(("R-1b04da42", f.relative_to(SRC).as_posix(), "." + m.group(2),
                            f"outline:{'+'.join(bd)}|borderless:{'+'.join(less)}"))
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


# ── 页签族：选中态方案（R-2183bc79）与选中不改变尺寸（R-b751b965） ─────────
# 硬句（AGENTS.md §5.2/§5.3）：
#   选中 = primary-container 底 + primary 文字；未选中 = 透明底 + 中性文字；
#   所有页签同高同圆角同内距同字重；选中态不得改变尺寸造成跳动。
# 判据只读族的基础态规则与选中态规则两条（族内变体如 `.seg--sub .seg__item` 是故意的
# 第二档，不在“同高”判据里；但它的选中态一样不许改尺寸/字重，按 on_sel 子串匹配兜住）。
# 令牌口径见 docs/design/ui-control-baseline.md §1.7 与 src/theme/hig.ts：
#   --hig-selected 与 --m3-primary-container 同值（p.selected），
#   --hig-accent-on-tint 与 --m3-on-primary-container 同值（p.accentOnTint）。
TAB_FAMILIES = [
    ("PageTabs", "components/layout/PageTabs.vue", ".pg-tabs__item", ".pg-tabs__item.is-on"),
    ("PageSubnav", "components/layout/PageSubnav.vue", ".pg-subnav a", ".pg-subnav a.is-on"),
    ("AppDrawerSeg", "components/apps/AppDrawer.vue", ".seg__item", '.seg__item[aria-selected="true"]'),
]
# 模板里 role="tab" 的静态 class 必须已登记为页签族，或在这里写明豁免理由。
ROLE_TAB_EXEMPT = {"list-chip", "chip"}
# list-chip：段头筛选 chip（容器高 30、带描边与计数），不是 §5 的页签。
# chip：v0 对象页页签条（ObjTabBar）的控件库 chip —— 唯一视觉基线 v0.css `.chip` /
# `.objtabbar`：未选中浅底 pill（line2）、选中 acc-soft + 主色字 + 600，非 §5 的 PageTabs 形态。
TAB_BG_ON = ("--hig-selected", "--m3-primary-container")
TAB_FG_ON = ("--hig-accent-on-tint", "--m3-on-primary-container")
TAB_FG_IDLE = ("--hig-text2", "--m3-on-surface-variant")
TAB_ON_NO_SIZE = {
    "height", "min-height", "max-height", "width", "min-width",
    "padding", "padding-top", "padding-right", "padding-bottom", "padding-left",
    "border-radius", "border-top-left-radius", "border-top-right-radius",
    "border-bottom-left-radius", "border-bottom-right-radius",
    "font-weight", "font-size", "letter-spacing", "border-width", "border",
}
ROLE_TAB_TAG = re.compile(r"<[a-zA-Z][\w-]*\b[^>]*>", re.S)


def _all_css_rules() -> list[tuple[str, str, str]]:
    """(相对路径, 选择器, 规则体) —— 与 scan_* 同一份输入。"""
    out = []
    for rel, text in _files():
        for sel, body in _rules(text):
            out.append((rel, sel, body))
    return out


def _decls(body: str) -> dict[str, str]:
    return {d.group(1).lower(): d.group(2).strip() for d in DECL.finditer(body)}


def tab_scheme_errors(fam_id: str, base_sel: str, on_sel: str, rules) -> list[str]:
    """R-2183bc79：基础态透明底 + 中性字；选中态容器底 + 强调字。"""
    errs: list[str] = []
    base = next(((rel, body) for rel, sel, body in rules if sel == base_sel), None)
    if base is None:
        errs.append(f"{fam_id}: 找不到基础态规则 `{base_sel}`")
    else:
        rel, body = base
        d = _decls(body)
        bg = d.get("background", d.get("background-color", "transparent"))
        if bg not in ("transparent", "none"):
            errs.append(f"{fam_id}: 未选中态底色 `{bg}`（{rel}）——硬句要求透明底")
        col = d.get("color", "")
        if not any(t in col for t in TAB_FG_IDLE):
            errs.append(f"{fam_id}: 未选中态文字 `{col}`（{rel}）——硬句要求中性文字")
    ons = [(rel, sel, body) for rel, sel, body in rules if on_sel in sel]
    if not ons:
        errs.append(f"{fam_id}: 找不到选中态规则 `{on_sel}`")
    for rel, sel, body in ons:
        d = _decls(body)
        bg = d.get("background", d.get("background-color", ""))
        if not any(t in bg for t in TAB_BG_ON):
            errs.append(f"{fam_id}: 选中态底色 `{bg}`（{rel} `{sel}`）——硬句要求 primary-container 一族")
        col = d.get("color", "")
        if not any(t in col for t in TAB_FG_ON):
            errs.append(f"{fam_id}: 选中态文字 `{col}`（{rel} `{sel}`）——硬句要求 primary 一族文字")
    return errs


def tab_stable_errors(fam_id: str, on_sel: str, rules) -> list[str]:
    """R-b751b965：选中态不得改尺寸/字重（改了 = 选中就跳一下）。"""
    ons = [(rel, sel, body) for rel, sel, body in rules if on_sel in sel]
    if not ons:
        return [f"{fam_id}: 找不到选中态规则 `{on_sel}`"]
    errs: list[str] = []
    for rel, sel, body in ons:
        for d in DECL.finditer(body):
            prop = d.group(1).lower()
            if prop in TAB_ON_NO_SIZE:
                errs.append(
                    f"{fam_id}: 选中态写了 `{prop}`（{rel} `{sel}`）——同高同圆角同内距同字重，选中不得跳动"
                )
    return errs


def role_tab_classes() -> set[str]:
    """模板里带 role="tab" 元素的静态 class（取第一个类名当族）。"""
    out: set[str] = set()
    for f in sorted(SRC.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        for m in ROLE_TAB_TAG.finditer(text):
            tag = m.group(0)
            if 'role="tab"' not in tag:
                continue
            cm = re.search(r'(?<!:)\bclass="([^"]+)"', tag)
            if cm:
                out.add(cm.group(1).split()[0])
    return out


def check_tab_families_registered() -> list[str]:
    """新出现的 role="tab" 族必须登记（不然它逃出选中态判据）。"""
    known = {b.split()[-1].lstrip(".") for _, _, b, _ in TAB_FAMILIES} | ROLE_TAB_EXEMPT
    return [f"未登记的 role=\"tab\" 族：`.{c}`" for c in sorted(role_tab_classes() - known)]


def check_tabs(kind: str, rules=None) -> list[str]:
    rules = _all_css_rules() if rules is None else rules
    errs: list[str] = []
    for fam_id, _file, base_sel, on_sel in TAB_FAMILIES:
        if kind == "scheme":
            errs += tab_scheme_errors(fam_id, base_sel, on_sel, rules)
        else:
            errs += tab_stable_errors(fam_id, on_sel, rules)
    if kind == "scheme":
        errs += check_tab_families_registered()
    return errs


# ── 同一页面只允许一套页签（R-33fa675a） ──────────────────────────────────
def check_single_tab_set() -> list[str]:
    """R-33fa675a：页面模板里只允许出现一套页签。

    统计视图（src/views/**/*.vue）中的页签控件：PageTabs、PageSubnav、n-tabs/NTabs，
    以及 role="tablist" 容器（class 含 list-chips 的段头筛选 chip 按 ROLE_TAB_EXEMPT 豁免）。
    同一页合计 > 1 即红，防「顶部一套页签、正文再一套」。
    """
    errs: list[str] = []
    views = SRC / "views"
    if not views.is_dir():
        return errs
    for f in sorted(views.rglob("*.vue")):
        text = f.read_text(encoding="utf-8", errors="ignore")
        found: list[str] = []
        for name, pat in (
            ("PageTabs", r"<PageTabs\b"),
            ("PageSubnav", r"<PageSubnav\b"),
            ("n-tabs", r"<n-tabs\b|<NTabs\b"),
        ):
            found += [name] * len(re.findall(pat, text))
        for m in ROLE_TAB_TAG.finditer(text):
            tag = m.group(0)
            if 'role="tablist"' not in tag:
                continue
            cm = re.search(r'(?<!:)\bclass="([^"]+)"', tag)
            classes = cm.group(1).split() if cm else []
            if "list-chips" in classes:
                continue
            found.append('role="tablist"')
        if len(found) > 1:
            errs.append(
                f"{f.relative_to(SRC).as_posix()} 出现 {len(found)} 套页签（{'+'.join(found)}）——同一页只允许一套"
            )
    return errs


# ── 侧栏当前项高亮（R-d2ff5bd9） ─────────────────────────────────────────
SIDE_BAR = "layouts/OstiumSiderBar.vue"


def check_sider_bar_highlight() -> list[str]:
    """硬句 §8.4：侧栏每一项都可点进对应页面；当前项高亮必须持续，不能点完就消失。

    结构判据：高亮只能由路由推出来（computed → railRowMatches(route.name/params/query)），
    不能靠点击写一个本地 ref——那样刷新或跳转会掉；每个行元素都要有 @click 调导航函数。
    """
    f = SRC / SIDE_BAR
    if not f.exists():
        return [f"{SIDE_BAR} 不存在（侧栏改名了？硬句 R-d2ff5bd9 需重新认对象）"]
    text = f.read_text(encoding="utf-8", errors="ignore")
    errs: list[str] = []
    m = re.search(r"const onKey = computed\(\(\) => \{(.*?)\n\}\);", text, re.S)
    if not m:
        errs.append(f"{SIDE_BAR} 找不到 onKey computed（高亮不来自路由就会点完就掉）")
    else:
        body = m.group(1)
        if "railRowMatches(" not in body:
            errs.append(f"{SIDE_BAR} onKey 没走 railRowMatches（路由/参数匹配函数）")
        if "route." not in body:
            errs.append(f"{SIDE_BAR} onKey 没读 route（高亮必须从路由推）")
    if not re.search(r"function isOn\(row: RailRow\): boolean \{\s*return row\.key === onKey\.value;\s*\}", text):
        errs.append(f"{SIDE_BAR} isOn(row) 不是 `row.key === onKey.value`（别把点击态混进高亮）")
    if re.search(r"\bonKey\s*=", text.replace("const onKey = computed", "")):
        errs.append(f"{SIDE_BAR} 有对 onKey 的赋值（高亮不得被点击改写）")
    for m in re.finditer(r'class="rt-obj"', text):
        start = text.rfind("<", 0, m.start())
        end = text.find(">", m.end())
        tag = text[start:end]
        if "@click=" not in tag:
            errs.append(f"{SIDE_BAR} 侧栏 .rt-obj 行缺 @click：点不进对应页面")
            break
    if re.search(r'class="rt-obj"', text) and "'is-on'" not in text:
        errs.append(f"{SIDE_BAR} 侧栏行没有 is-on 绑定：当前项不会高亮")
    if not re.search(r"function openRow\(row: RailRow\) \{.*?router\.push\(", text, re.S):
        errs.append(f"{SIDE_BAR} openRow 没调 router.push：行点了不跳转")
    return errs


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
    viol += scan_button_geometry(files, nbutton_classes())
    viol += scan_button_outline_mix()
    icon_hard, icon_soft = check_icons()
    viol += icon_soft
    hard = {"R-1eff5fb4": check_pg_page_flex(), "R-7588bf10": check_rc_card_height(),
            "R-937f462e": icon_hard,
            "R-2183bc79": check_tabs("scheme"), "R-b751b965": check_tabs("stable"),
            "R-d2ff5bd9": check_sider_bar_highlight(),
            "R-33fa675a": check_single_tab_set(),
            "R-f9091e00": text_danger_errors() + check_pg_head_buttons()}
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

    # 页签族（R-2183bc79 选中态方案 / R-b751b965 选中不改尺寸）：喂合成规则表
    tab_good = [
        ("x.vue", ".t-item",
         "height: 28px; background: transparent; color: var(--hig-text2); font-weight: 500;"),
        ("x.vue", ".t-item.is-on", "background: var(--hig-selected); color: var(--hig-accent-on-tint);"),
    ]
    expect("tab_scheme_ok", tab_scheme_errors("T", ".t-item", ".t-item.is-on", tab_good), False)
    expect("tab_scheme_off_bg", tab_scheme_errors("T", ".t-item", ".t-item.is-on", [
        ("x.vue", ".t-item", "background: transparent; color: var(--hig-text2);"),
        ("x.vue", ".t-item.is-on", "background: #ffffff; color: var(--hig-accent-on-tint);"),
    ]), True)
    expect("tab_scheme_off_fg", tab_scheme_errors("T", ".t-item", ".t-item.is-on", [
        ("x.vue", ".t-item", "background: transparent; color: var(--hig-text2);"),
        ("x.vue", ".t-item.is-on", "background: var(--hig-selected); color: #ffffff;"),
    ]), True)
    expect("tab_scheme_idle_bg", tab_scheme_errors("T", ".t-item", ".t-item.is-on", [
        ("x.vue", ".t-item", "background: var(--v0-panel); color: var(--hig-text2);"),
        ("x.vue", ".t-item.is-on", "background: var(--hig-selected); color: var(--hig-accent-on-tint);"),
    ]), True)
    expect("tab_scheme_missing_on", tab_scheme_errors("T", ".t-item", ".t-item.is-on", [
        ("x.vue", ".t-item", "background: transparent; color: var(--hig-text2);"),
    ]), True)
    expect("tab_stable_ok", tab_stable_errors("T", ".t-item.is-on", tab_good), False)
    expect("tab_stable_weight", tab_stable_errors("T", ".t-item.is-on", [
        ("x.vue", ".t-item.is-on",
         "background: var(--hig-selected); color: var(--hig-accent-on-tint); font-weight: 600;"),
    ]), True)
    expect("tab_stable_padding", tab_stable_errors("T", ".t-item.is-on", [
        ("x.vue", ".t--sub .t-item.is-on", "padding: 0 8px;"),
    ]), True)
    expect("tab_stable_color_ok", tab_stable_errors("T", ".t-item.is-on", [
        ("x.vue", ".t-item.is-on", "background: var(--hig-selected); color: var(--hig-accent-on-tint);"),
    ]), False)

    # 按钮几何（R-0b6f2d53）：给 n-button 或其挂载类写死几何必须红，只上色/主题层不红
    expect("btn_geom_deep", scan_button_geometry(
        [("x.vue", ".a :deep(.n-button) { height: 40px; }")], set()), True)
    expect("btn_geom_custom", scan_button_geometry(
        [("x.vue", ".app-btn { border-radius: 8px; }")], {"app-btn"}), True)
    expect("btn_geom_pad", scan_button_geometry(
        [("x.vue", ".app-btn--danger { padding-inline: 6px; }")], {"app-btn--danger"}), True)
    expect("btn_geom_color_only", scan_button_geometry(
        [("x.vue", ".app-btn { color: #fff; }")], {"app-btn"}), False)
    expect("btn_geom_other", scan_button_geometry(
        [("x.vue", ".foo .bar { height: 40px; }")], {"app-btn"}), False)
    expect("btn_geom_theme", scan_button_geometry(
        [("styles/hig.css", ".n-button { height: 32px; }")], set()), False)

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
        # 新页签族没登记（不在 TAB_FAMILIES / 豁免表里）必须红：否则它逃出选中态判据
        (page / "views/NewTab.vue").write_text(
            '<template><button role="tab" class="zz-tab">x</button></template>\n', encoding="utf-8")
        expect("tab_unregistered", check_tab_families_registered(), True)
        (page / "views/NewTab.vue").unlink()
        expect("tab_registered", check_tab_families_registered(), False)
        # 同一页只允许一套页签（R-33fa675a）：两套红，单套 + 段头筛选 chip 绿
        tv = page / "views/TabSets.vue"
        tv.write_text(
            '<template><PageTabs :items="a" v-model="x" /><PageSubnav :items="b" /></template>\n',
            encoding="utf-8")
        expect("tab_two_sets", check_single_tab_set(), True)
        tv.write_text(
            '<template><PageTabs :items="a" v-model="x" />'
            '<div class="list-chips" role="tablist"><button role="tab" class="list-chip">x</button></div>'
            '</template>\n', encoding="utf-8")
        expect("tab_single_plus_chips", check_single_tab_set(), False)
        tv.write_text('<template><div class="pg-switch" role="tablist"></div></template>\n',
                      encoding="utf-8")
        expect("tab_single_role", check_single_tab_set(), False)
        tv.unlink()
        # text 型危险按钮（R-f9091e00）：表格行内合法，页头/状态卡里必须红
        dv = page / "views/DangerBtn.vue"
        dv.write_text('<template><n-data-table><template #action><n-button text type="error">删'
                      '</n-button></template></n-data-table></template>\n', encoding="utf-8")
        expect("danger_text_in_table", text_danger_errors(), False)
        dv.write_text('<template><div class="app-card"><n-button text type="error">卸载</n-button>'
                      '</div></template>\n', encoding="utf-8")
        expect("danger_text_in_card", text_danger_errors(), True)
        dv.write_text('<template><div><n-button text>取消</n-button><n-button type="error">卸载'
                      '</n-button></div></template>\n', encoding="utf-8")
        expect("danger_text_not_danger", text_danger_errors(), False)
        dv.write_text('<template><div><n-button text :type="x ? \'error\' : \'default\'">卸载'
                      '</n-button></div></template>\n', encoding="utf-8")
        expect("danger_text_dynamic_type", text_danger_errors(), True)
        dv.write_text('<template><ListTable :cols="c" :rows="r"><template #op="{ row }">'
                      '<n-button text type="error">删</n-button></template></ListTable></template>\n',
                      encoding="utf-8")
        expect("danger_text_in_listtable", text_danger_errors(), False)
        dv.write_text('<template><div class="app-card"><NButton text type="error">卸载</NButton>'
                      '</div></template>\n', encoding="utf-8")
        expect("danger_text_upper_card", text_danger_errors(), True)
        dv.unlink()
        # 页头动作按钮 32 高（R-f9091e00 后半）：small/large 红，缺省与 text 返回链绿，CSS 写 38 红
        hv = page / "views/HeadBtn.vue"
        hv.write_text('<template><div class="pg-head"><div class="pg-actions">'
                      '<n-button size="small">存</n-button></div></div></template>\n', encoding="utf-8")
        expect("pghead_btn_small", check_pg_head_buttons([]), True)
        hv.write_text('<template><div class="pg-head"><div class="pg-actions">'
                      '<n-button type="primary">存</n-button></div></div></template>\n', encoding="utf-8")
        expect("pghead_btn_default", check_pg_head_buttons([]), False)
        hv.write_text('<template><div class="pg-head"><n-button text size="small">返回</n-button>'
                      '<div class="pg-actions"><n-button size="large">存</n-button></div></div></template>\n',
                      encoding="utf-8")
        expect("pghead_btn_large", check_pg_head_buttons([]), True)
        hv.write_text('<template><div class="pg-head"><n-button text size="small">返回</n-button>'
                      '</div></template>\n', encoding="utf-8")
        expect("pghead_btn_text_exempt", check_pg_head_buttons([]), False)
        expect("pghead_css_38", check_pg_head_buttons(
            [("x.vue", ".pg-head .pg-actions .n-button { height: 38px; }")]), True)
        expect("pghead_css_32", check_pg_head_buttons(
            [("x.vue", ".pg-head .pg-actions .n-button { height: 32px; }")]), False)
        expect("pghead_css_var", check_pg_head_buttons(
            [("x.vue", ".pg-head .pg-actions .n-button { height: var(--hig-ctl-h); }")]), False)
        expect("pghead_css_other", check_pg_head_buttons(
            [("x.vue", ".x-other .n-button { height: 38px; }")]), False)
        hv.write_text('<template><div class="pg-head"><NButton size="small">存</NButton>'
                      '</div></template>\n', encoding="utf-8")
        expect("pghead_upper_small", check_pg_head_buttons([]), True)
        hv.write_text('<template><section class="pg-card frp-status">'
                      '<div class="frp-status-actions"><NButton size="small">启</NButton></div>'
                      '</section></template>\n', encoding="utf-8")
        expect("statuscard_upper_small", check_pg_head_buttons([]), True)
        hv.write_text('<template><section class="pg-card frp-status">'
                      '<div class="frp-status-actions"><NButton>启</NButton></div>'
                      '</section></template>\n', encoding="utf-8")
        expect("statuscard_default", check_pg_head_buttons([]), False)
        expect("statuscard_css_38", check_pg_head_buttons(
            [("x.vue", ".frp-status-actions .n-button { height: 38px; }")]), True)
        expect("statuscard_css_32", check_pg_head_buttons(
            [("x.vue", ".frp-status-actions .n-button { height: 32px; }")]), False)
        hv.unlink()
        # 同区按钮轮廓混排（R-1b04da42）：有轮廓 + 无轮廓红，同族绿，非动作区不判
        ov = page / "views/OutlineMix.vue"
        ov.write_text('<template><div class="pg-actions"><n-button>存</n-button>'
                      '<n-button text>取消</n-button></div></template>\n', encoding="utf-8")
        expect("outline_mix", scan_button_outline_mix(), True)
        ov.write_text('<template><div class="pg-actions"><n-button type="primary">存</n-button>'
                      '<n-button secondary>取消</n-button></div></template>\n', encoding="utf-8")
        expect("outline_same", scan_button_outline_mix(), False)
        ov.write_text('<template><div class="pg-actions"><n-button text>取消</n-button>'
                      '<n-button quaternary>清</n-button></div></template>\n', encoding="utf-8")
        expect("outline_ghost_pair", scan_button_outline_mix(), False)
        ov.write_text('<template><div class="pg-actions"><n-button quaternary>清</n-button>'
                      '<n-button>存</n-button></div></template>\n', encoding="utf-8")
        expect("outline_ghost_mix", scan_button_outline_mix(), True)
        ov.write_text('<template><div class="other-box"><n-button>存</n-button>'
                      '<n-button text>取消</n-button></div></template>\n', encoding="utf-8")
        expect("outline_nonregion", scan_button_outline_mix(), False)
        ov.unlink()

        icons = root / "icons"
        (icons / "icons").mkdir(parents=True)
        (icons / "icons/lucide.gen.ts").write_text("x", encoding="utf-8")
        SRC = icons
        h, s = check_icons()
        expect("icons_missing", h, True)  # 没有登记表必须红
        expect("icons_soft", s, False)

        # 侧栏高亮（R-d2ff5bd9）：源码里必须是路由推导 + 行可点击
        bar = root / "bar"
        (bar / "layouts").mkdir(parents=True)
        side = bar / "layouts/OstiumSiderBar.vue"
        good_side = (
            '<script setup lang="ts">\n'
            "const onKey = computed(() => {\n"
            "  const hit = allRows.value.find((r) =>\n"
            "    railRowMatches(r, String(route.name), route.params, activeMenu.value, route.query),\n"
            "  );\n"
            "  return hit?.key ?? null;\n"
            "});\n"
            "function isOn(row: RailRow): boolean {\n"
            "  return row.key === onKey.value;\n"
            "}\n"
            "function openRow(row: RailRow) {\n"
            "  router.push({ name: row.name });\n"
            "}\n"
            "</script>\n"
            '<template>\n  <button class="rt-obj" :class="{ \'is-on\': isOn(row) }" '
            '@click="openRow(row)"></button>\n</template>\n'
        )
        SRC = bar
        side.write_text(good_side, encoding="utf-8")
        expect("sider_ok", check_sider_bar_highlight(), False)
        side.write_text(good_side.replace(' @click="openRow(row)"', ""), encoding="utf-8")
        expect("sider_no_click", check_sider_bar_highlight(), True)
        side.write_text(
            good_side.replace("return row.key === onKey.value;", "return row.key === picked.value;"),
            encoding="utf-8")
        expect("sider_click_state", check_sider_bar_highlight(), True)
        side.write_text(good_side.replace("railRowMatches(r, ", "matchByLabel(r, "), encoding="utf-8")
        expect("sider_no_route_match", check_sider_bar_highlight(), True)
        side.write_text(good_side.replace("  return hit?.key ?? null;\n", "  return hit?.key ?? null;\n"
                                          "});\nlet onKey = ref(null);\n", 1), encoding="utf-8")
        expect("sider_assign_onkey", check_sider_bar_highlight(), True)
        side.unlink()
        expect("sider_missing_file", check_sider_bar_highlight(), True)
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
