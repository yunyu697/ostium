#!/usr/bin/env python3
"""U3 易用性「看得懂」专业概念页可视锚点盘点（基线 + 机核）。

判据（可证伪）：
  A1 模板内有 concept-anchor 块（`<ConceptAnchor` 或 `data-testid="concept-anchor"`）。
  A2 锚点必须覆盖四段：是什么 / 在哪一层 / 影响谁 / 当前生效值。
  A3 当前生效值必须绑定页面真实状态（模板里有插值），不能是静态文案。
  A4 锚点至少包含一个路径/链路/层级结构（由组件内部保证，页面侧只认组件用法）。

本脚本只做静态枚举：先数每页模板里有没有锚点记号，再给人工表当底账。
`--selftest` 在内存里对一页模板加/去锚点，确认计数会红会绿。
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
WEB = ROOT / "landscape-webui" / "src" / "views"

# 27 个专业概念页（按用户会遇到的机制/策略/对象关系定义；纯清单、日志、工具、设置枢纽不计）。
PAGES = [
    ("Flow.vue", "分流策略 Flow", "策略"),
    ("FlowDetail.vue", "单条 Flow", "策略"),
    ("RuleChain.vue", "规则链判定", "策略"),
    ("status/EgressScopes.vue", "出口范围", "策略"),
    ("Wiring.vue", "应用接线", "策略"),
    ("Rules.vue", "分流规则清单", "策略"),
    ("NetSettings.vue", "接口与分区", "上网"),
    ("Topology.vue", "网络拓扑", "上网"),
    ("GuestNetwork.vue", "访客 / IoT 隔离网络", "上网"),
    ("WifiGuestAp.vue", "Wi-Fi 访客 AP", "上网"),
    ("WanQuality.vue", "WAN 质量", "上网"),
    ("WanFailover.vue", "WAN 故障转移", "上网"),
    ("LinkDetail.vue", "单条链路", "上网"),
    ("LinkQuality.vue", "链路质量", "上网"),
    ("LinkSettings.vue", "链路 WAN 设置", "上网"),
    ("WireGuard.vue", "WireGuard 隧道", "隧道/穿透"),
    ("Frp.vue", "FRP 内网穿透", "隧道/穿透"),
    ("status/RoutingForward.vue", "路由转发", "状态/协议"),
    ("status/Ipv6Status.vue", "IPv6 状态与前缀", "状态/协议"),
    ("firewall/Firewall.vue", "防火墙", "安全"),
    ("firewall/StaticNatMappingV4.vue", "IPv4 端口映射", "安全"),
    ("firewall/StaticNatMappingV6.vue", "IPv6 端口映射", "安全"),
    ("firewall/UpnpDmz.vue", "UPnP / DMZ", "安全"),
    ("dns/DnsUpstream.vue", "DNS 上游", "安全"),
    ("dns/DnsRedirect.vue", "DNS 重定向", "安全"),
    ("Guard.vue", "登录防护", "安全"),
    ("Gateway.vue", "服务网关", "安全"),
]

ANCHOR_TAG = re.compile(r"<ConceptAnchor\b")
ANCHOR_MARK = re.compile(r'data-testid="concept-anchor"')
LEDE = re.compile(r'pg-lede|class="[^"]*lede')


def template_of(text: str) -> str:
    start = text.find("<template>")
    if start < 0:
        return ""
    end = text.find("<script", start)
    if end < 0:
        end = text.find("<style", start)
    if end < 0:
        end = len(text)
    return text[start:end]


def count_anchor(template: str) -> int:
    return len(ANCHOR_TAG.findall(template)) + len(ANCHOR_MARK.findall(template))


def inspect(path: Path) -> dict:
    text = path.read_text(encoding="utf-8")
    tpl = template_of(text)
    return {
        "has_lede": bool(LEDE.search(tpl)),
        "svg": tpl.count("<svg"),
        "anchor": count_anchor(tpl),
    }


def selftest() -> int:
    ok = 0
    sample = "<template><div class='pg-page'><div class='pg-head'>x</div></div></template>"
    if count_anchor(template_of(sample)) == 0:
        ok += 1
    injected = (
        "<template><div class='pg-page'><div class='pg-head'>x</div>"
        "<section data-testid=\"concept-anchor\">a</section></div></template>"
    )
    if count_anchor(template_of(injected)) == 1:
        ok += 1
    with_component = "<template><ConceptAnchor :what=\"x\" /></template>"
    if count_anchor(template_of(with_component)) == 1:
        ok += 1
    if ok != 3:
        print(f"SELFTEST FAIL {ok}/3")
        return 1
    print("SELFTEST PASS 3/3（无锚点=0；注入 data-testid=1；注入组件=1）")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()

    rows = []
    missing = []
    for rel, name, group in PAGES:
        path = WEB / rel
        if not path.exists():
            missing.append(rel)
            continue
        data = inspect(path)
        rows.append((group, rel, name, data))

    if missing:
        print("缺失页面: " + ", ".join(missing), file=sys.stderr)
        return 1

    print(f"{'组':<8} {'页面':<32} {'概念':<18} lede svg anchor")
    for group, rel, name, data in rows:
        print(
            f"{group:<8} {rel:<32} {name:<18} "
            f"{int(data['has_lede']):>4} {data['svg']:>3} {data['anchor']:>6}"
        )
    total = len(rows)
    anchored = sum(1 for _, _, _, d in rows if d["anchor"] > 0)
    with_lede = sum(1 for _, _, _, d in rows if d["has_lede"])
    print(f"TOTAL pages={total} anchor={anchored} lede={with_lede}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
