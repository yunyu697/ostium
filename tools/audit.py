#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""提交前体检——薄壳。

自己不做判据，只负责找到真身、把本仓库的 contract-probe.json 递过去。查找顺序：
  1. 同目录的 contract-probe.py（把快照放进仓库的形态）
  2. $UFA_HOME/scripts/contract-probe.py
  3. 平台技能目录（装了 ui-feature-audit 技能的形态，首选）

第 3 种形态最好：判据只有一份，随技能分发，仓库里不用留副本。
前两种是给没装技能的机器兜底。

用法：
    python tools/audit.py            # 只看 P0/P1
    python tools/audit.py --all      # 连 P2
    python tools/audit.py --json     # 机读
退出码沿用真身：0 全过 / 1 有 P0 或 P1 / 2 没找到判据或配置 / 3 自检没过。
"""
from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
HERE = Path(__file__).resolve().parent
CONFIG = REPO / "contract-probe.json"
PROBE_REL = Path("scripts") / "contract-probe.py"


def candidates():
    out = [HERE / "contract-probe.py"]
    env = os.environ.get("UFA_HOME")
    if env:
        out.append(Path(env) / PROBE_REL)
    home = Path.home()
    for s in (
        home / "AppData" / "Local" / "Doubao" / "User Data" / "Default",
        home / "Library" / "Application Support" / "Doubao" / "Default",
        home,
    ):
        out.append(s / ".doubao" / "agent_mode" / "workspace" / ".user_skills" / "ui-feature-audit" / PROBE_REL)
    return out


def locate():
    for p in candidates():
        if p.exists():
            return p
    return None


def main():
    if not CONFIG.exists():
        print(f"缺配置 {CONFIG}：在仓库根写一份，最小只要 py / ui.js / ui.html")
        return 2
    probe = locate()
    if probe is None:
        print("找不到判据 contract-probe.py（同目录、$UFA_HOME、技能目录都没有）。")
        print("装 ui-feature-audit 技能，或把快照放进 tools/；也可设 UFA_HOME 指过去。")
        print("找不到时不做任何校验——不拿过期副本假装体检过了。")
        return 2
    cmd = [sys.executable, str(probe), "--config", str(CONFIG), "--root", str(REPO)] + sys.argv[1:]
    return subprocess.call(cmd)


if __name__ == "__main__":
    sys.exit(main())
