#!/usr/bin/env python3
"""rules-gates.tsv「静」类硬句的静态闸（第一批 5 条）。

每条检查对应 AGENTS.md 一条硬句（规则 id 即 rules-gates.tsv 的 id），失败时打印规则
id 与它在 AGENTS.md 的行号。为什么要它：这几条硬句此前只写在文档里，没有任何脚本读它们，
2026-12-31 的 WSL 体积守卫就是这么失效的（规则在、闸没有/闸没接线）。

覆盖：
  R-d9761c97  git config core.hooksPath 必须为 .githooks（否则 pre-commit 不跑）
              两腿：① 永远查「仓库里有可用的安装入口」——scripts/install_hooks.sh 存在、
              即写 core.hooksPath .githooks、两个钩子在 git 索引里是 100755；② 在本机
              （非 CI）再查真实配置。CI 上查不到第②腿，脚本会打印 ⏭ 而不是当绿。
  R-47cf9817  每个含测试的 workspace 包都必须在 ci_local.sh 有 test-* 门禁
  R-1b5c184b  release_220.sh 必须先 wsl_sync_tree 同步构建副本，再 cargo build
  R-6bb89386  release_220.sh 必须构建并上传前端（build_webpage.sh + deploy --web）
  R-354eaaf9  宿主不得存在第二份构建副本缓存（~/ostium/target）
  R-67b04d8d  规则链解释接口只读：trace_rule_chain / load_snapshot 不得含写配置或下发调用
  R-e53d9bd3  设备阻断 map `device_guard_blocked_mac` 不靠 `LIBBPF_PIN_BY_NAME` 自动 pin，
              由 `pin_and_reuse_map` 显式复用已有 pin（要真跑得 CAP_BPF，只能静态判；判的是
              「重建会不会换掉正在生效的阻断」这个真实失效面。skel 判定腿要看生成物，
              干净检出里 `src/bpf_rs/*.skel.rs` 不存在，那腿打 ⏭，权威来源是 C 头）

用法：
  python3 scripts/check_rule_static.py            # 体检（红 = exit 1）
  python3 scripts/check_rule_static.py --self-test  # 注入已知违规，必须逐条判红
"""
from __future__ import annotations

import hashlib
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CI_LOCAL = ROOT / "scripts/ci_local.sh"
RELEASE = ROOT / "scripts/release_220.sh"
AGENTS = ROOT / "AGENTS.md"
CARGO = ROOT / "Cargo.toml"
HOOKS_INSTALLER = ROOT / "scripts/install_hooks.sh"
HOOK_NAMES = ("pre-commit", "pre-push")
RULE_TRACE = ROOT / "landscape-webserver/src/services/rule_trace.rs"
DEVICE_GUARD_HEADER = ROOT / "landscape-ebpf/src/bpf/route/device_guard.h"
DEVICE_GUARD_SKEL = ROOT / "landscape-ebpf/src/bpf_rs/tc_lan_ingress_route.skel.rs"
DEVICE_GUARD_CHAIN = ROOT / "landscape-ebpf/src/chain/xdp_lan_route.rs"
RULE_TRACE_WRITE = re.compile(
    r"\.(?:create|update|delete|insert|upsert|save|apply|publish|reload|restart"
    r"|set_[a-z_]+|add_[a-z_]+|remove_[a-z_]+)\s*\(")

TEST_MARK = re.compile(r"#\[(?:tokio::)?test\]|#\[cfg\(test\)\]")


def agents_line(rid: str) -> int:
    for i, l in enumerate(AGENTS.read_text(encoding="utf-8").splitlines(), 1):
        if l.startswith("## 12."):
            break
        if "R-" + hashlib.sha1(l.strip().encode()).hexdigest()[:8] == rid:
            return i
    return 0


def in_ci() -> bool:
    """在 GitHub Actions / 其他 CI 里：宿主本地状态（钩子配置、本机缓存目录）判不了。"""
    return bool(os.environ.get("GITHUB_ACTIONS") or os.environ.get("CI"))


def check_hooks_path(repo: Path, expected: str = ".githooks") -> list[str]:
    """R-d9761c97 第②腿：钩子只在本机生效，core.hooksPath 不是 .githooks 等于没有 pre-commit。"""
    if not (repo / ".git").exists():
        return []  # 构建副本 / 源码包没有 .git，不适用
    r = subprocess.run(["git", "-C", str(repo), "config", "--get", "core.hooksPath"],
                       capture_output=True, text=True)
    val = r.stdout.strip()
    if r.returncode != 0 or val != expected:
        return [f"core.hooksPath={val or '(未设置)'}，应为 {expected}：git config core.hooksPath {expected}"]
    return []


def check_hooks_installer(repo: Path) -> list[str]:
    """R-d9761c97 第①腿：仓库必须自带「一条命令配好钩子」的入口，且钩子本身可执行。

    第②腿（本机真配了没有）在 CI 上无从判定，但「入口在不在、写得对不对」两处都能判。
    没有入口时这条硬句就只能靠人记得手敲，正是 2026-12-31 查出的失效形态。
    """
    errs: list[str] = []
    if not HOOKS_INSTALLER.is_file():
        errs.append(f"缺 {HOOKS_INSTALLER.relative_to(repo)}：配钩子没有可执行入口，只能靠人记得手敲")
    else:
        text = HOOKS_INSTALLER.read_text(encoding="utf-8", errors="ignore")
        if "core.hooksPath .githooks" not in text:
            errs.append("scripts/install_hooks.sh 没有写 core.hooksPath .githooks（配了也不算开启钩子）")

    for h in HOOK_NAMES:
        p = repo / ".githooks" / h
        if not p.is_file():
            errs.append(f"缺钩子 .githooks/{h}")
            continue
        # git 索引模式才是权威：靠 fs 的 x 位在 /mnt/c 这类挂载上不可信。
        mode = ""
        if (repo / ".git").exists():
            r = subprocess.run(["git", "-C", str(repo), "ls-files", "-s", f".githooks/{h}"],
                               capture_output=True, text=True)
            mode = r.stdout.split()[0] if r.stdout.strip() else ""
        if mode and mode != "100755":
            errs.append(f".githooks/{h} 索引模式 {mode}≠100755：git 会静默跳过它"
                        f"（chmod +x .githooks/{h} && git add --chmod=+x .githooks/{h}）")
        elif not mode and not os.access(p, os.X_OK):
            errs.append(f".githooks/{h} 不可执行：git 会静默跳过它（chmod +x .githooks/{h}）")
    return errs


def _members(toml_text: str) -> list[str]:
    m = re.search(r"members\s*=\s*\[(.*?)\]", toml_text, re.S)
    if not m:
        return []
    return re.findall(r'"([^"]+)"', m.group(1))


def _test_gated_members(ci_text: str) -> set[str]:
    """ci_local.sh 里所有 run_gate test-* 的函数体跑了 cargo test -p <包> 的包名集合。"""
    covered: set[str] = set()
    for m in re.finditer(r"^\s*run_gate\s+(test-\S+)\s+(\w+)", ci_text, re.M):
        fn = m.group(2)
        body = re.search(r"^%s\(\)\s*\{(.*?)^\}" % re.escape(fn), ci_text, re.M | re.S)
        if not body:
            continue
        text = body.group(1)
        if "cargo test" not in text:
            continue
        for pkg in re.findall(r"-p\s+([A-Za-z0-9_/-]+)", text):
            covered.add(pkg)
    return covered


def check_test_matrix(toml_text: str, ci_text: str, has_tests: dict[str, bool],
                      pkg_names: dict[str, str] | None = None) -> list[str]:
    """R-47cf9817：含测试的包没进 test-* 门禁 = 门禁黑洞（测试只在本地跑过）。

    pkg_names 是「成员目录 → 包名」映射（-p 用的是包名，不是目录名）。
    例外只认 PRIVILEGED 里写明的需要内核特权的包——它们仍算缺口，由缺口行打印。
    """
    covered = _test_gated_members(ci_text)
    errs = []
    for m in _members(toml_text):
        pkg = (pkg_names or {}).get(m, m)
        if has_tests.get(m) and pkg not in covered and pkg not in PRIVILEGED:
            errs.append(f"包 {pkg}（{m}）含测试但 ci_local.sh 没有跑它的 test-* 门禁（cargo test -p {pkg}）")
    return errs


# 需要内核特权、在非 root 门禁里跑不起来的包（2026-12-31 实测）。
# 不是豁免：根因未修完前它们算缺口，主流程会逐条打印出来。
PRIVILEGED = {
    "landscape-dns": "需 CAP_NET_ADMIN 设 SO_MARK（root 下 428 项全绿；非 root 全挂 EPERM）",
    "landscape-ebpf": "需 CAP_BPF 建 map（root 下 102 过 2 挂；非 root 27 项 EPERM）",
}


def check_release_sync(text: str) -> list[str]:
    """R-1b5c184b：先同步构建副本再编译；反过来等于编译旧源码。"""
    errs = []
    if "wsl_sync_tree" not in text:
        errs.append("release_220.sh 没有调用 wsl_sync_tree 同步构建副本")
    if "landscape-build" not in text:
        errs.append("release_220.sh 未使用 ~/landscape-build 构建副本")
    lines = text.splitlines()
    sync_at = [i for i, l in enumerate(lines) if "wsl_sync_tree" in l]
    build_at = [i for i, l in enumerate(lines) if "cargo build" in l]
    if sync_at and build_at and not any(s < b for s in sync_at for b in build_at):
        errs.append("release_220.sh 的 wsl_sync_tree 都在 cargo build 之后，先编译了旧源码")
    return errs


def check_release_web(text: str) -> list[str]:
    """R-6bb89386：发布必须构建并上传前端，只换二进制会让 web_index_sha256 对不上。"""
    errs = []
    if "build_webpage.sh" not in text:
        errs.append("release_220.sh 没有调用 build_webpage.sh")
    if "--web" not in text:
        errs.append("release_220.sh 的 deploy_220.sh 没有带 --web")
    return errs


def check_build_copy(home: Path) -> list[str]:
    """R-354eaaf9：~/ostium 不得再有 target（两份构建缓存曾合计 240 GB）。"""
    if (home / "ostium" / "target").exists():
        return [f"{home / 'ostium' / 'target'} 存在：旧克隆的构建缓存，rm -rf 它"]
    return []


def _rust_fn(text: str, sig: str) -> str | None:
    """取顶层 Rust 函数块：源码缩进决定了函数收尾是行首 `}`。"""
    m = re.search(re.escape(sig) + r"[\s\S]*?\n}", text)
    return m.group(0) if m else None


def check_rule_trace_readonly(text: str) -> list[str]:
    """R-67b04d8d：规则链解释接口只读配置与 eBPF pinned map，不得写配置或下发数据面。"""
    errs: list[str] = []
    for sig, what in (
        ("async fn trace_rule_chain", "接口处理函数"),
        ("async fn load_snapshot", "快照读取函数"),
    ):
        body = _rust_fn(text, sig)
        if body is None:
            errs.append(f"rule_trace.rs 找不到{what} {sig}")
            continue
        m = RULE_TRACE_WRITE.search(body)
        if m:
            errs.append(f"{sig} 含写操作调用 {m.group(0)}（解释器必须只读）")
    return errs


DEVICE_GUARD_PIN = re.compile(
    r"pin_and_reuse_map\(\s*&mut\s+[\w.]*\.maps\.device_guard_blocked_mac\s*,"
    r"\s*&paths\.device_guard_blocked_mac\s*,?\s*\)")


def check_device_guard_pin(
    header: str, skel: str | None, chain: str
) -> list[str]:
    """R-e53d9bd3：`device_guard_blocked_mac` 不靠 `LIBBPF_PIN_BY_NAME` 自动 pin。

    阻断权威点是 LAN ingress TC 上这张 map，用户态按 MAC 往里写。自动 pin 会在
    「重建 skel」时换掉已有 map（旧 pin 被覆盖、新对象从空 map 起步），正在被阻断
    的设备就静默解封了。所以 C 头不得带 `LIBBPF_PIN_BY_NAME`，由 Rust 侧
    `pin_and_reuse_map` 复用已有 pin。

    `skel` 传的是 libbpf-cargo 的生成物（`landscape-ebpf/.gitignore` 里的
    `src/bpf_rs/*.skel.rs`），干净检出里不存在，所以只在本机有生成物时才判那一腿：
    生成的 `map("x", true)` 与 C 里的 `LIBBPF_PIN_BY_NAME` 一一对应（实测
    `wan_trie_arena` 就是 true），C 头才是权威来源。
    """
    errs: list[str] = []
    m = re.search(r"\}?\s*device_guard_blocked_mac\s+SEC\(\"\.maps\"\);", header)
    if not m:
        errs.append("device_guard.h 里找不到 device_guard_blocked_mac SEC(\".maps\") 定义")
    else:
        start = header.rfind("struct {", 0, m.start())
        mdecl = header[start if start >= 0 else 0 : m.end()]
        if "LIBBPF_PIN_BY_NAME" in mdecl:
            errs.append("device_guard_blocked_mac 带 LIBBPF_PIN_BY_NAME：重建时会换掉已有 pin map")
    if skel is not None:
        if re.search(r'map\(\s*"device_guard_blocked_mac"\s*,\s*true\s*\)', skel):
            errs.append("生成的 skel 绑定把 device_guard_blocked_mac 的 pin_by_name 打开成了 true")
        if not re.search(r'map\(\s*"device_guard_blocked_mac"\s*,\s*false\s*\)', skel):
            errs.append('生成的 skel 绑定缺 map("device_guard_blocked_mac", false)')
    if not DEVICE_GUARD_PIN.search(chain):
        errs.append("xdp_lan_route.rs 没有 pin_and_reuse_map(&mut ...maps.device_guard_blocked_mac, "
                    "&paths.device_guard_blocked_mac)：不是显式复用 pin")
    if re.search(r"pin_or_reuse_map\([\s\S]{0,200}device_guard_blocked_mac", chain):
        errs.append("device_guard_blocked_mac 用了 pin_or_reuse_map：必须是 pin_and_reuse_map")
    return errs


def scan_members() -> dict[str, bool]:
    out: dict[str, bool] = {}
    for m in _members(CARGO.read_text(encoding="utf-8")):
        d = ROOT / m
        has = (d / "tests").is_dir()
        if not has:
            for p in d.rglob("*.rs"):
                if "target" in p.parts:
                    continue
                try:
                    if TEST_MARK.search(p.read_text(encoding="utf-8", errors="ignore")):
                        has = True
                        break
                except OSError:
                    pass
        out[m] = has
    return out


def self_test() -> int:
    """每条检查喂一个已知违规必须报红、喂合规输入必须为空。"""
    import tempfile

    bad = 0
    proven: list[str] = []

    def expect(name: str, errs: list[str], want_red: bool) -> None:
        nonlocal bad
        if bool(errs) != want_red:
            print(f"  ✗ self-test {name}：{'应红却绿' if want_red else '应绿却红'} {errs}")
            bad += 1
        elif name not in proven:
            proven.append(name)

    td1 = tempfile.TemporaryDirectory()
    td2 = tempfile.TemporaryDirectory()
    try:
        subprocess.run(["git", "init", "-q", td1.name], check=True)
        expect("hooksPath", check_hooks_path(Path(td1.name)), True)
        subprocess.run(["git", "-C", td1.name, "config", "core.hooksPath", ".githooks"], check=True)
        expect("hooksPath", check_hooks_path(Path(td1.name)), False)

        # 安装入口 + 钩子可执行：先全缺（应红），再补齐（应绿），最后摘掉 x 位（应红）。
        tdr = Path(td1.name)
        expect("hooks_installer", check_hooks_installer(tdr), True)
        (tdr / "scripts").mkdir()
        (tdr / "scripts/install_hooks.sh").write_text(
            "git config core.hooksPath .githooks\n", encoding="utf-8")
        (tdr / ".githooks").mkdir()
        for h in ("pre-commit", "pre-push"):
            (tdr / ".githooks" / h).write_text("#!/usr/bin/env sh\n", encoding="utf-8")
        subprocess.run(["git", "-C", td1.name, "add", "--chmod=+x",
                        ".githooks/pre-commit", ".githooks/pre-push"], check=True)
        expect("hooks_installer", check_hooks_installer(tdr), False)
        subprocess.run(["git", "-C", td1.name, "add", "--chmod=-x", ".githooks/pre-push"], check=True)
        expect("hooks_installer", check_hooks_installer(tdr), True)
        subprocess.run(["git", "-C", td1.name, "add", "--chmod=+x", ".githooks/pre-push"], check=True)

        toml = 'members = [\n "crate-a",\n "crate-b",\n]\n'
        ci = 'run_gate test-a test_a\n\ntest_a() {\n    cargo test --locked -p crate-a --lib\n}\n'
        expect("test_matrix", check_test_matrix(toml, ci, {"crate-a": True, "crate-b": True}), True)
        expect("test_matrix", check_test_matrix(toml, ci, {"crate-a": True, "crate-b": False}), False)

        good = 'wsl_sync_tree a b\ncargo build --profile release\n~/landscape-build\n'
        rev = 'cargo build --profile release\nwsl_sync_tree a b\n~/landscape-build\n'
        nosync = 'cargo build --profile release\n~/landscape-build\n'
        expect("release_sync", check_release_sync(good), False)
        expect("release_sync", check_release_sync(rev), True)
        expect("release_sync", check_release_sync(nosync), True)

        expect("release_web", check_release_web('bash scripts/build_webpage.sh\nbash scripts/deploy_220.sh --web\n'), False)
        expect("release_web", check_release_web('bash scripts/deploy_220.sh --host x\n'), True)

        rt_good = (
            "async fn trace_rule_chain() {\n"
            "    let snapshot = load_snapshot(&state, &req).await?;\n"
            "    LandscapeApiResp::success(evaluate(&snapshot, &req))\n"
            "}\n\n"
            "async fn load_snapshot() -> Result<(), E> {\n"
            "    let flows = state.managed.flow_rule_service.list().await?;\n"
            "    Ok(())\n"
            "}\n"
        )
        expect("rule_trace_readonly", check_rule_trace_readonly(rt_good), False)
        rt_bad = rt_good.replace(
            "let flows =",
            "state.managed.flow_rule_service.update(x).await?;\n    let flows =",
        )
        expect("rule_trace_readonly", check_rule_trace_readonly(rt_bad), True)
        expect("rule_trace_readonly", check_rule_trace_readonly("async fn trace_rule_chain() {}\n"), True)

        dg_header = (
            "struct {\n"
            "    __uint(type, BPF_MAP_TYPE_HASH);\n"
            "    __uint(max_entries, 1024);\n"
            "} device_guard_blocked_mac SEC(\".maps\");\n"
        )
        dg_skel = '            .map("device_guard_blocked_mac", false)\n'
        dg_chain = (
            "    crate::bpf_ctx!(\n"
            "        pin_and_reuse_map(\n"
            "            &mut intro_open_skel.maps.device_guard_blocked_mac,\n"
            "            &paths.device_guard_blocked_mac\n"
            "        ),\n"
            '        "tc_lan_ingress_route pin device_guard_blocked_mac"\n'
            "    )?;\n"
        )
        expect("device_guard_pin", check_device_guard_pin(dg_header, dg_skel, dg_chain), False)
        # 生成物不在干净检出里：这一腿跳过，C 头 + 链侧仍然判。
        expect("device_guard_pin", check_device_guard_pin(dg_header, None, dg_chain), False)
        expect("device_guard_pin", check_device_guard_pin(dg_header, None, ""), True)
        expect(
            "device_guard_pin",
            check_device_guard_pin(
                dg_header.replace(
                    "__uint(max_entries, 1024);",
                    "__uint(max_entries, 1024);\n    __uint(map_flags, 1 | LIBBPF_PIN_BY_NAME);",
                ),
                dg_skel,
                dg_chain,
            ),
            True,
        )
        expect(
            "device_guard_pin",
            check_device_guard_pin(dg_header, dg_skel.replace("false", "true"), dg_chain),
            True,
        )
        expect("device_guard_pin", check_device_guard_pin(dg_header, dg_skel, ""), True)
        expect(
            "device_guard_pin",
            check_device_guard_pin(
                dg_header, dg_skel, dg_chain.replace("pin_and_reuse_map", "pin_or_reuse_map")
            ),
            True,
        )

        (Path(td2.name) / "ostium" / "target").mkdir(parents=True)
        expect("build_copy", check_build_copy(Path(td2.name)), True)
        (Path(td2.name) / "ostium" / "target").rmdir()
        expect("build_copy", check_build_copy(Path(td2.name)), False)
    finally:
        td1.cleanup()
        td2.cleanup()

    if bad:
        print(f"[rule-static] self-test 红：{bad} 项")
        return 1
    print(f"[rule-static] self-test 通过：{len(proven)} 条检查红绿都验过")
    return 0


def main() -> int:
    if "--self-test" in sys.argv:
        return self_test()

    fails: list[str] = []
    passed = 0

    def report(rid: str, errs: list[str]) -> None:
        nonlocal passed
        ln = agents_line(rid)
        if errs:
            for e in errs:
                fails.append(f"{rid} (AGENTS.md:{ln}) {e}")
        else:
            passed += 1
            print(f"  ✓ {rid} AGENTS.md:{ln}")

    report("R-d9761c97", check_hooks_installer(ROOT) + ([] if in_ci() else check_hooks_path(ROOT)))
    if in_ci():
        print("  ⏭ R-d9761c97 第②腿（本机 core.hooksPath 实际取值）不适用：CI runner 不是开发机，"
              "本机配置只能在本机判；CI 查的是安装入口与钩子模式位")
    names = {}
    for m in _members(CARGO.read_text(encoding="utf-8")):
        ct = ROOT / m / "Cargo.toml"
        if ct.exists():
            mm = re.search(r'^\s*name\s*=\s*"([^"]+)"', ct.read_text(encoding="utf-8"), re.M)
            if mm:
                names[m] = mm.group(1)
    report("R-47cf9817", check_test_matrix(
        CARGO.read_text(encoding="utf-8"), CI_LOCAL.read_text(encoding="utf-8"), scan_members(), names))
    report("R-1b5c184b", check_release_sync(RELEASE.read_text(encoding="utf-8")))
    report("R-6bb89386", check_release_web(RELEASE.read_text(encoding="utf-8")))
    report("R-354eaaf9", check_build_copy(Path.home()))
    report("R-67b04d8d", check_rule_trace_readonly(RULE_TRACE.read_text(encoding="utf-8")))
    for f in (DEVICE_GUARD_HEADER, DEVICE_GUARD_CHAIN):
        if not f.is_file():
            fails.append(f"R-e53d9bd3 缺文件：{f.relative_to(ROOT)}")
    if DEVICE_GUARD_HEADER.is_file() and DEVICE_GUARD_CHAIN.is_file():
        skel_text = (
            DEVICE_GUARD_SKEL.read_text(encoding="utf-8") if DEVICE_GUARD_SKEL.is_file() else None
        )
        if skel_text is None:
            print("  ⏭ R-e53d9bd3 生成物腿（skel 绑定 map(...,false)）不适用："
                  "src/bpf_rs/*.skel.rs 是构建生成物、不入库，干净检出里没有；"
                  "pin_by_name 的权威来源是 C 头是否带 LIBBPF_PIN_BY_NAME，这条仍在判")
        report(
            "R-e53d9bd3",
            check_device_guard_pin(
                DEVICE_GUARD_HEADER.read_text(encoding="utf-8"),
                skel_text,
                DEVICE_GUARD_CHAIN.read_text(encoding="utf-8"),
            ),
        )
    if in_ci():
        print("  ⏭ R-354eaaf9 只查宿主 home 下的旧克隆：CI runner 上恒为空，这条在 CI 是空跑（不作为覆盖凭据）")

    # 需要特权的包算缺口，不算通过：每次跑都打印，不让它静默。
    for pkg, why in PRIVILEGED.items():
        print(f"  ⏳ R-47cf9817 缺口：{pkg} 无门禁（{why}）")

    for f in fails:
        print("  ✗ " + f)
    print(f"[rule-static] 通过 {passed} 条，红 {len(fails)} 项")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
