# -*- coding: utf-8 -*-
"""U1-a 每页起点盘点复跑脚本（只读，不改仓库）。

读 landscape-webui/src/views 下 18 页 + components/overview 下 8 个组件，按
docs/design/audit-2026-12-31-u1/README.md §1 三条判据输出三列读数：

  C1  首屏主行动：页面第一个 pg-head / ov-bar 块里 type="primary" 的原始个数
  C2  空态块：块级空态块数 / 其中带可点控件（OverviewEmpty 带 to+label、n-empty
      带 #extra/@click、ListTable 带 empty-to/empty-label、块内有 button/router-link）
  C3  异常态给下一步：页面取数错误块（loadError / load_error / requestError /
      historyError / recordsError / sqmError）总数 / 其中块内含可点控件（button /
      router-link）的块数

用法：
  python docs/design/audit-2026-12-31-u1/audit.py            # 出读数
  python docs/design/audit-2026-12-31-u1/audit.py --selftest # 内存回放，验证判据会红
"""
import io
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.normpath(os.path.join(HERE, "..", "..", "..", "landscape-webui", "src"))
ROOT = os.path.join(SRC, "views")
OVROOT = os.path.join(SRC, "components", "overview")

PAGES = ["Overview.vue", "Links.vue", "LinkDetail.vue", "LinkQuality.vue", "LinkSettings.vue",
         "NetSettings.vue", "WanQuality.vue", "WanFailover.vue", "Speedtest.vue", "Topology.vue",
         "RuleChain.vue", "Rules.vue", "Guard.vue", "Capture.vue", "WifiGuestAp.vue",
         "GuestNetwork.vue", "Config.vue", "Gateway.vue"]

# 块级空态的类名记号（gnet-empty / rc-empty / ld-toverflow__empty 是 n-empty / OverviewEmpty 的外壳，不重复记）
DIVSET = {"ov-lc-empty", "ov-eg-empty", "lq-empty-plot", "lq-seg__empty", "ld-health__empty",
          "wq-chart__empty", "wq-seg__empty", "wq-rec-empty", "wf-empty", "spt-empty",
          "pg-sel__empty", "list-empty", "add-empty", "ov-empty", "ls-empty",
          "wf-events-empty", "gd-logs-empty"}
TAG_RE = re.compile(r"<(/?)([A-Za-z][\w-]*)")


def tag_end(src, i):
    """i 指向 '<'；返回到配对 '>' 之后的下标（跳过引号里的 '>'）。"""
    q = None
    while i < len(src):
        c = src[i]
        if q:
            if c == q:
                q = None
        elif c in "\"'":
            q = c
        elif c == ">":
            return i + 1
        i += 1
    return len(src)


def balanced_div(src, start):
    i = start
    depth = 0
    while i < len(src):
        m = TAG_RE.match(src, i)
        if m and m.group(2) == "div":
            e = tag_end(src, m.start())
            if m.group(1) == "/":
                depth -= 1
                i = e
                if depth == 0:
                    return src[start:i]
                continue
            if src[m.start():e].rstrip().endswith("/>"):
                if depth == 0:
                    return src[start:e]
                i = e
                continue
            depth += 1
            i = e
            continue
        i += 1
    return src[start:]


def head_block(tpl):
    m = re.search(r'<div\b[^>]*class="(?:pg-head[^"]*|ov-bar)"[^>]*>', tpl)
    if not m:
        return ""
    return balanced_div(tpl, m.start())


def c1(tpl):
    """返回 (primary 原始个数, head 块长度)。互斥对、弹层两条修正由人按 §1.1 口径核。"""
    h = head_block(tpl)
    return h.count('type="primary"'), len(h)


def element_at(tpl, i, tag):
    e = tag_end(tpl, i)
    open_tag = tpl[i:e]
    if tag != "div":
        if open_tag.rstrip().endswith("/>"):
            return open_tag
        j = tpl.find("</%s>" % tag, e)
        return tpl[i:(j + len(tag) + 3) if j != -1 else e]
    if open_tag.rstrip().endswith("/>"):
        return open_tag
    return balanced_div(tpl, i)


def blocks(tpl):
    out = []
    for m in re.finditer(r"<OverviewEmpty\b", tpl):
        out.append(("OverviewEmpty", element_at(tpl, m.start(), "OverviewEmpty")))
    for m in re.finditer(r"<n-empty\b", tpl):
        out.append(("n-empty", element_at(tpl, m.start(), "n-empty")))
    for m in re.finditer(r"<ListTable\b", tpl):
        e = tag_end(tpl, m.start())
        tag = tpl[m.start():e]
        if "empty-title" in tag:
            out.append(("ListTable", element_at(tpl, m.start(), "ListTable")))
    for m in re.finditer(r"<([A-Za-z][\w-]*)\b", tpl):
        if m.group(0).startswith("</"):
            continue
        tag = m.group(1)
        if tag in ("OverviewEmpty", "n-empty", "ListTable"):
            continue
        e = tag_end(tpl, m.start())
        open_tag = tpl[m.start():e]
        cm = re.search(r'(?<!:)class="([^"]*)"', open_tag)
        if not cm:
            continue
        base = cm.group(1).split()[0]
        if base in DIVSET:
            out.append(("block:" + base, element_at(tpl, m.start(), tag)))
    return out


def has_action(kind, snip):
    if kind == "OverviewEmpty":
        return ("to=" in snip) and ("label" in snip)
    if kind == "n-empty":
        return ("#extra" in snip) or ("@click" in snip)
    if kind == "ListTable":
        return ("empty-label" in snip) and (
            ("empty-to" in snip) or ("empty-clickable" in snip)
        )
    return bool(re.search(r"<button|<router-link|RouterLink|@click", snip))


ERROR_TOKENS = re.compile(
    r"\b(?:loadError|load_error|requestError|historyError|recordsError|sqmError)\b"
)


def error_blocks(tpl):
    out = []
    for m in re.finditer(r"<([A-Za-z][\w-]*)\b", tpl):
        tag = m.group(1)
        e = tag_end(tpl, m.start())
        open_tag = tpl[m.start():e]
        cm = re.search(r'\bv-(?:if|else-if)="([^"]*)"', open_tag)
        if not cm or not ERROR_TOKENS.search(cm.group(1)):
            continue
        snip = element_at(tpl, m.start(), tag)
        out.append((tag, snip))
    return out


def has_retry(snip):
    return bool(re.search(r"<button\b|<router-link\b|<RouterLink\b|<n-button\b", snip))


def c3(tpl):
    bs = error_blocks(tpl)
    return len(bs), sum(1 for _t, sn in bs if has_retry(sn))


def tpl_of(path):
    s = io.open(path, encoding="utf-8").read()
    return s[s.find("<template>"):s.rfind("</template>")]


def run():
    rows = []
    for name in PAGES:
        tpl = tpl_of(os.path.join(ROOT, name))
        prim, hlen = c1(tpl)
        bs = blocks(tpl)
        act = sum(1 for k, sn in bs if has_action(k, sn))
        c3_total, c3_act = c3(tpl)
        rows.append((name, prim, len(bs), act, c3_total, c3_act))
        kinds = ",".join("%s%s" % (k.split(":")[-1], "+" if has_action(k, sn) else "") for k, sn in bs)
        print("%-18s C1=%d  C2=%d/%d  C3=%d/%d  [%s]" % (name, prim, act, len(bs), c3_act, c3_total, kinds))
    print("TOTAL page-level C2=%d action=%d" % (sum(x[2] for x in rows), sum(x[3] for x in rows)))
    print("TOTAL page-level C3=%d action=%d" % (sum(x[4] for x in rows), sum(x[5] for x in rows)))
    return rows


def overview():
    tot = {}
    detail = []
    for name in sorted(os.listdir(OVROOT)):
        if not name.endswith(".vue"):
            continue
        tpl = tpl_of(os.path.join(OVROOT, name))
        for k, sn in blocks(tpl):
            key = k.split(":")[-1]
            a = tot.setdefault(key, [0, 0])
            a[0] += 1
            if has_action(k, sn):
                a[1] += 1
            detail.append("%s:%s%s" % (name, key, "+" if has_action(k, sn) else ""))
    print("overview:", tot, "total=", sum(v[0] for v in tot.values()), "action=", sum(v[1] for v in tot.values()))
    print("   ", "; ".join(detail))


def selftest():
    tpl = tpl_of(os.path.join(ROOT, "Links.vue"))
    before, after = c1(tpl)[0], c1(tpl.replace('type="primary"', 'type="secondary"', 1))[0]
    print("selftest Links C1: %d -> %d (expect 1 -> 0)" % (before, after))
    tpl = tpl_of(os.path.join(ROOT, "GuestNetwork.vue"))
    b1 = [(k, has_action(k, sn)) for k, sn in blocks(tpl)]
    tpl2 = re.sub(r"<template #extra>.*?</template>", "", tpl, flags=re.S)
    b2 = [(k, has_action(k, sn)) for k, sn in blocks(tpl2)]
    print("selftest GuestNetwork C2 action: %s -> %s (expect True -> False)" % (b1, b2))
    tpl = tpl_of(os.path.join(ROOT, "WifiGuestAp.vue"))
    b1 = c3(tpl)
    tpl2 = re.sub(r"<button[\s\S]*?wifi_guest_ap\.retry[\s\S]*?</button>", "", tpl)
    b2 = c3(tpl2)
    print("selftest WifiGuestAp c3: %s -> %s (expect (1, 1) -> (1, 0))" % (b1, b2))
    tpl = tpl_of(os.path.join(ROOT, "Overview.vue"))
    b1 = c3(tpl)
    tpl2 = re.sub(r"<button[\s\S]*?common\.retry[\s\S]*?</button>", "", tpl)
    b2 = c3(tpl2)
    print("selftest Overview c3: %s -> %s (expect (1, 1) -> (1, 0))" % (b1, b2))
    tpl = tpl_of(os.path.join(ROOT, "NetSettings.vue"))
    b1 = [(k, has_action(k, sn)) for k, sn in blocks(tpl) if k == "ListTable"]
    tpl2 = re.sub(r'\s*:?empty-label="[^"]*"', "", tpl, count=1)
    b2 = [(k, has_action(k, sn)) for k, sn in blocks(tpl2) if k == "ListTable"]
    print("selftest NetSettings ListTable action: %s -> %s (expect [True] -> [False])" % (b1, b2))


if __name__ == "__main__":
    run()
    overview()
    if "--selftest" in sys.argv:
        selftest()
