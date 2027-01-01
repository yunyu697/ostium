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
DEVICE_GUARD_TC = ROOT / "landscape-ebpf/src/bpf/tc_lan_ingress_route.bpf.c"
DEVICE_GUARD_APPLY = ROOT / "landscape-webserver/src/system/device_guard.rs"
DEVICE_GUARD_MIRROR = ROOT / "landscape-ebpf/src/maps/route/wan.rs"
TS_RUNTIME = ROOT / "landscape-webserver/src/apps/runtime.rs"
PORTAL = ROOT / "landscape-webserver/src/platform/portal.rs"
MAIN_RS = ROOT / "landscape-webserver/src/main.rs"
PLATFORM = ROOT / "landscape-webserver/src/platform"
WEBUI_SRC = ROOT / "landscape-webui/src"
ADGUARD = ROOT / "landscape-webserver/src/platform/adguard.rs"
WIRING = ROOT / "landscape-webserver/src/apps/wiring.rs"
WAN_FAILOVER = ROOT / "landscape-webserver/src/system/wan_failover.rs"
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


def _between(text: str, start: str, end: str) -> str:
    i = text.find(start)
    if i < 0:
        return ""
    j = text.find(end, i + len(start))
    return text[i:] if j < 0 else text[i:j]


DEVICE_GUARD_TC_USE = re.compile(r"device_guard_mac_blocked\(\s*skb\s*\)")


def check_device_guard_mirror(mirror: str) -> list[str]:
    """R-e53d9bd3 后半：下发必须镜像到所有同名 `device_guard_bl` 活动 map 实例。

    map 名在内核里截到 15 字节（`device_guard_blocked_mac` → `device_guard_bl`），
    skeleton 可能让 TC 程序落在没复用 pin 的匿名实例上；只写 pinned 路径就会出现
    「nft 已阻断、TC 仍放行」的假生效。这条是上一批漏掉的另一半：当时只判了
    「不靠自动 pin」，没判「写的时候找齐所有活动实例」。
    """
    body = _rust_fn(mirror, "pub fn set_device_guard_blocked_macs")
    if body is None:
        return ["wan.rs 找不到 set_device_guard_blocked_macs：下发入口不在，镜像无从谈起"]
    errs: list[str] = []
    if "bpf_map_get_next_id" not in body or "from_map_id" not in body:
        errs.append("set_device_guard_blocked_macs 没有遍历内核活动 map id"
                    "（缺 bpf_map_get_next_id / from_map_id）")
    if 'starts_with("device_guard_bl")' not in body:
        errs.append('set_device_guard_blocked_macs 没按内核截断名 "device_guard_bl" 找活动实例')
    if "key_size() == 6" not in body or "value_size() == 1" not in body:
        errs.append("set_device_guard_blocked_macs 没按 key 6 / value 1 的形状过滤实例："
                    "会写错同前缀的别的 map")
    return errs


def check_device_guard_authority(tc_c: str, apply: str) -> list[str]:
    """R-df03920f：阻断权威点在 LAN ingress TC，nft 只是兜底与记录。

    包在 `tc_lan_ingress_route` 里就被分流/重定向，进不了 netfilter 的 `forward`
    钩子，所以「nft 里加了 drop 就算阻断」是假生效。判据三条：TC 程序真的读这张
    集合；下发时 nft 与 eBPF 集合一起写；nft 的 forward 兜底规则不能删。
    """
    errs: list[str] = []
    if '#include "route/device_guard.h"' not in tc_c:
        errs.append("tc_lan_ingress_route.bpf.c 没 include route/device_guard.h："
                    "TC ingress 侧根本没读阻断集合")
    hits = len(DEVICE_GUARD_TC_USE.findall(tc_c))
    if hits < 2:
        errs.append(f"tc_lan_ingress_route.bpf.c 只有 {hits} 处判 device_guard_mac_blocked(skb)"
                    "：两条 ingress 主路径都要判")
    nft = _rust_fn(apply, "fn render_nft_script")
    if nft is None:
        errs.append("device_guard.rs 找不到 render_nft_script：nft 记录腿不在")
    else:
        if "blocked_mac" not in nft:
            errs.append("render_nft_script 没有 blocked_mac 集合：nft 记录腿丢了")
        if "forward ether saddr @blocked_mac drop" not in nft:
            errs.append("render_nft_script 不再保留 forward 兜底 drop 规则")
    idx = apply.find("render_nft_script(&targets)")
    if idx < 0:
        errs.append("device_guard.rs 下发时没有调 render_nft_script(&targets)")
    elif "set_device_guard_blocked_macs(" not in apply[idx: idx + 4000]:
        errs.append("下发时只写 nft、没同时写 eBPF 集合 set_device_guard_blocked_macs："
                    "这就是「nft 已阻断、TC 仍放行」的假生效")
    return errs


def check_tailscale_online_from_cli(runtime: str) -> list[str]:
    """R-50af201c：Tailscale 运行态/节点身份/对端信息只从 CLI JSON 取，不编在线状态。"""
    errs: list[str] = []
    if 'ts_json(&["status", "--json"])' not in runtime:
        errs.append('runtime.rs 没有 `tailscale status --json`：运行态与对端只能来自 CLI')
    if 'ts_json(&["switch", "--list", "--json"])' not in runtime:
        errs.append("runtime.rs 没有 `tailscale switch --list --json`：tailnet 列表来源不在")
    if '"online": ts_bool(p, "Online")' not in runtime:
        errs.append("对端在线字段不是取 status --json 的 Online：等于自己编在线状态")
    if re.search(r'"online"\s*:\s*true', runtime):
        errs.append('出现硬编码 "online": true：伪造在线状态')
    if 'blank("Unreachable"' not in runtime:
        errs.append("读不到 tailscaled 时没有回 Unreachable：会把读失败糊成在线")
    return errs


def check_portal_direct_health(portal: str, webui: dict[str, str]) -> list[str]:
    """R-dbdae0cc：直连只登记入口、不接管登录；健康只报「端口可连」；
    上游只监听 127.0.0.1 的应用必须用代理模式（模型声明 upstream_bind，
    后端 normalize 拒 direct+loopback，界面在 loopback 时禁选直连）。"""
    errs: list[str] = []
    view = re.search(r"pub struct PortalAppView \{[\s\S]*?\n\}", portal)
    if view is None:
        errs.append("portal.rs 找不到 PortalAppView：端口可连这一栏的名字判不了")
    elif "upstream_open: bool" not in view.group(0):
        errs.append("PortalAppView 不再用 upstream_open 命名端口可连："
                    "叫 healthy/available 就是把 TCP 通当成应用可用")
    probe = _rust_fn(portal, "async fn upstream_open")
    if probe is None:
        errs.append("portal.rs 找不到 upstream_open：健康探测腿不在")
    else:
        if "TcpStream::connect" not in probe:
            errs.append("upstream_open 不是端口探测")
        if "timeout(" not in probe:
            errs.append("upstream_open 没有超时：一个不回 SYN 的端口会把面板拖住")
    ticket = _rust_fn(portal, "pub async fn portal_ticket")
    if ticket is None:
        errs.append("portal.rs 找不到 portal_ticket")
    else:
        direct = ticket.find('if app.mode != "proxy"')
        issue = ticket.find("issue_ticket")
        if direct < 0:
            errs.append("portal_ticket 没把直连模式挡在发票据之前")
        elif issue >= 0 and direct > issue:
            errs.append("portal_ticket 先发票再判模式：直连模式也会被门户接管登录")
    proxy = _rust_fn(portal, "async fn proxy_portal(")
    if proxy is None:
        errs.append("portal.rs 找不到 proxy_portal")
    elif 'if app.mode != "proxy"' not in proxy:
        errs.append("proxy_portal 没拒绝直连模式：直连应用会被门户代理接管登录")

    app = re.search(r"pub struct PortalApp \{[\s\S]*?\n\}", portal)
    if app is None or "upstream_bind: String" not in app.group(0):
        errs.append("PortalApp 没有声明 upstream_bind：判不了上游是否只监听 127.0.0.1")
    norm = _rust_fn(portal, "fn normalize_app")
    if norm is None:
        errs.append("portal.rs 找不到 normalize_app：上游绑定范围校验腿不在")
    else:
        if 'app.upstream_bind == "loopback" && app.mode == "direct"' not in norm:
            errs.append("normalize_app 没拒绝 loopback+direct：只监听 127.0.0.1 的应用会被直连绕过代理")
        if '"loopback"' not in norm or '"lan"' not in norm:
            errs.append("normalize_app 没有把 upstream_bind 限定在 loopback/lan")
    create = _rust_fn(portal, "pub async fn create_portal_app")
    if create is None or "normalize_app(input)" not in create:
        errs.append("create_portal_app 没经过 normalize_app：新建入口可绕过上游绑定校验")
    update = _rust_fn(portal, "pub async fn update_portal_app")
    if update is None or "apply_update_identity(&id, input)" not in update:
        errs.append("update_portal_app 没经过 apply_update_identity：更新入口可绕过上游绑定校验")

    api = webui.get("api/portal.ts", "")
    if api.count('upstream_bind: "loopback" | "lan";') < 2:
        errs.append("api/portal.ts 的 PortalApp/PortalAppInput 未同时声明 upstream_bind")
    vue = re.sub(r"\s+", " ", webui.get("views/Portal.vue", ""))
    for needle, msg in [
        ('disabled: form.upstream_bind === "loopback"',
         "Portal.vue 在 loopback 下没有禁用直连选项"),
        ('if (value === "loopback" && form.mode === "direct") form.mode = "proxy";',
         "Portal.vue 切回 loopback 时没有把直连改回代理"),
        ("upstream_bind: form.upstream_bind,",
         "Portal.vue 保存请求没带 upstream_bind"),
        ('form.upstream_bind = app.upstream_bind ?? "lan";',
         "Portal.vue 编辑回填没带 upstream_bind"),
        ('t("portal.field_upstream_bind")',
         "Portal.vue 表单没有上游监听范围字段"),
    ]:
        if needle not in vue:
            errs.append(msg)
    for lang in ("zh", "en"):
        i18n = webui.get(f"i18n/{lang}/portal/index.ts", "")
        for key in ("field_upstream_bind", "bind_loopback", "bind_lan"):
            if key not in i18n:
                errs.append(f"{lang}/portal 缺文案键 {key}")
    return errs


def check_platform_scope(
    main_rs: str, services: str, compose: str, backup: str, webui: dict[str, str]
) -> list[str]:
    """R-fd5a7dcc：平台层只走 `/api/v1/platform/*`，状态来自真实命令与真实文件。

    「Compose 删除与备份恢复必须二次确认」这半句还没有实现（界面 remove/restore
    直接调接口），registry 记 `部分`，不冒充有闸。
    """
    errs: list[str] = []
    v1 = _between(main_rs, "// /api/v1", "// /api/ws")
    if '.nest("/platform", platform_router)' not in v1:
        errs.append('main.rs 的 /api/v1 段里没有 .nest("/platform", platform_router)')

    if 'run_timeout("systemctl", &["is-active"' not in services:
        errs.append("services.rs 的运行态不是 `systemctl is-active`")
    if "dpkg-query" not in services or "install ok installed" not in services:
        errs.append("services.rs 的 installed 不是取 `dpkg-query -W -f=${Status}` 的 install ok installed")
    uninstall = _rust_fn(services, "pub async fn uninstall_service")
    if uninstall is None:
        errs.append("services.rs 找不到 uninstall_service")
    else:
        if "apt-get remove" not in uninstall:
            errs.append("uninstall_service 没走 `apt-get remove`")
        if "purge" in uninstall:
            errs.append("uninstall_service 用了 purge：数据目录会被删掉")
        if "remove_dir_all" in uninstall:
            errs.append("uninstall_service 删了数据目录：卸载只 apt remove")
        if '"kept"' not in uninstall:
            errs.append('uninstall_service 没有回 "kept"（数据目录保留清单）')

    if '"ps"' not in compose or '"--format"' not in compose:
        errs.append("compose.rs 的工作负载状态不是 `docker compose ps --format json`")
    if "std::fs::metadata" not in backup:
        errs.append("backup.rs 备份体积不是取真实文件 metadata")
    if "sha256sum" not in backup:
        errs.append("backup.rs 备份校验不是真 sha256")

    hits = [(rel, txt) for rel, txt in webui.items() if "/api/v1/platform" in txt]
    if not hits:
        errs.append("前端没有任何 /api/v1/platform 调用：平台层接口没接线")
    for rel, _ in hits:
        if not rel.startswith("api/"):
            errs.append(f"{rel} 直接拼了 /api/v1/platform：平台调用必须走 api/ 层")
    for rel in (
        "api/platform.ts",
        "api/platformAdguard.ts",
        "api/platformFail2ban.ts",
        "api/platformMosquitto.ts",
        "api/portal.ts",
    ):
        txt = webui.get(rel)
        if txt is None:
            errs.append(f"缺 {rel}")
        elif 'baseURL: "/api/v1/platform' not in txt:
            errs.append(f"{rel} 的 baseURL 不是 /api/v1/platform/*")
    for rel, action in (
        ("components/platform/ComposeWorkloadsCard.vue", "remove(item)"),
        ("components/platform/AppDataBackupCard.vue", "restore(current, file)"),
    ):
        txt = webui.get(rel)
        if txt is None:
            errs.append(f"缺 {rel}")
        elif "<n-popconfirm" not in txt:
            errs.append(f"{rel} 没有 n-popconfirm：Compose 删除与备份恢复不可逆，必须二次确认")
        elif action not in txt:
            errs.append(f"{rel} 的确认气泡没有绑到 {action}：确认框成了摆设")
    return errs


def check_adguard_cache_clear(adguard: str, wiring: str, failover: str) -> list[str]:
    """R-98432ae6：过滤缓存默认关闭；scope 切换与失效切换必须清 `POST /control/cache/clear`。

    清理是尽力而为：函数返回 `()`，没装/没运行/没密码都直接返回，失败只
    `tracing::warn!` 落地——切换不能因为清缓存失败而算失败。
    """
    errs: list[str] = []
    if "cache_size: 0" not in adguard:
        errs.append("initial_config 里没有 `cache_size: 0`：缓存默认关闭被改掉了")
    if "/control/cache/clear" not in adguard:
        errs.append("adguard.rs 里没有 `/control/cache/clear`：清理接口没接")
    body = _rust_fn(adguard, "pub async fn clear_cache")
    if body is None:
        errs.append("adguard.rs 找不到 clear_cache")
    else:
        if "-> Result" in body:
            errs.append("clear_cache 返回 Result：调用方会被迫阻断切换")
        if "tracing::warn!" not in body:
            errs.append("clear_cache 失败没有 tracing::warn!：失败就静默了")
        if "unit_state()" not in body:
            errs.append("clear_cache 没先判 unit 在跑：没运行时去打接口只会脏日志")
    switch = _rust_fn(wiring, "async fn apply_scope_switch")
    if switch is None:
        errs.append("wiring.rs 找不到 apply_scope_switch")
    elif 'adguard::clear_cache("scope-switch")' not in switch:
        errs.append("apply_scope_switch 没清 AdGuard 过滤缓存：换出口后旧解析结果还留着")
    apply_block = _between(failover, "if should_apply_selection {", "check_egress_route")
    if 'adguard::clear_cache("wan-failover")' not in apply_block:
        errs.append("wan_failover 换默认出口后没清 AdGuard 过滤缓存")
    return errs


HA_AUDIT = ROOT / "docs/design/audit-2026-12-27-m5/README.md"
WIFI_AUDIT = ROOT / "docs/design/audit-2026-12-22-f3/README.md"
LINK_DIAG = ROOT / "landscape-webserver/src/system/link_diag.rs"
WSL_GUARD = ROOT / "scripts/wsl_disk_guard.ps1"
DEPLOY_220 = ROOT / "scripts/deploy_220.sh"
LINK_HISTORY_GUARD = ROOT / "scripts/check_link_diag_history.sh"
PROGRESS_MD = ROOT / "docs/design/PROGRESS.md"
CLAIM_NEG = ("不得", "禁止", "不允许", "不写", "不作", "不能", "不应", "未", "非", "不")
DUAL_CLAIM_RE = re.compile(
    r"双机(?:真机互备)?(?:已验证|实测|验收通过)|已具备双机|双机高可用已|双机真机互备已"
)
WIFI_CLAIM_RE = re.compile(
    r"物理无线网卡[^。\n]{0,16}(?:已验证|已实测|验收通过|实测通过)"
    r"|物理射频[^。\n]{0,16}(?:已验证|已实测|验收通过|实测通过)"
)
UPS_FAKE_CLAIM_RE = re.compile(
    r"(?:UPS|ups)[^。\n]{0,30}(?:正样本|在线)[^。\n]{0,20}(?:已验证|已实测|实测通过|验收通过)"
)
CARRIER_RESET_CLAIM_RE = re.compile(
    r"carrier_changes[^。\n]{0,16}(已归零|已清零|归零|清零)"
)
PHYSICAL_LINK_CLAIM_RE = re.compile(
    r"(?:真实网线|物理网卡|物理链路|物理端口)?(?:插拔|拔插)[^。\n]{0,16}(?:已验证|已实测|验收通过|实测通过)"
    r"|物理(?:网卡|链路|端口)[^。\n]{0,16}(?:已验证|已实测|验收通过|实测通过)"
)
COVER_CLAIM_RE = re.compile(
    r"(IPv6|多\s*LAN|多LAN|访客网[^。\n]{0,12}例外)[^。\n]{0,30}(已覆盖|覆盖完成|已验收覆盖|验收通过)"
)


def _claim_negated(line: str, pos: int) -> bool:
    prefix = line[max(0, pos - 24):pos]
    return any(tok in prefix for tok in CLAIM_NEG)


def scan_claim_docs(files: list[tuple[str, str]], pat: re.Pattern) -> list[str]:
    """按行扫描正向越界宣称；同一行命中词前 24 字出现否定词则豁免。"""
    errs: list[str] = []
    for rel, text in files:
        for lineno, line in enumerate(text.splitlines(), 1):
            for m in pat.finditer(line):
                pos = m.start(m.lastindex) if m.lastindex else m.start()
                if not _claim_negated(line, pos):
                    errs.append(f"{rel}:{lineno} 正向越界宣称「{m.group(0)}」")
    return errs


def scan_dual_machine_claims(files: list[tuple[str, str]]) -> list[str]:
    """R-3447fc47：不得把无第二台主机的现场说成「双机已验证/双机实测/双机验收通过」。"""
    return scan_claim_docs(files, DUAL_CLAIM_RE)


def check_ha_audit_labels(text: str) -> list[str]:
    """R-3447fc47：合成对端验收记录必须明标「合成对端」「非第二台真机」。"""
    errs: list[str] = []
    if "合成对端" not in text:
        errs.append(f"{HA_AUDIT.relative_to(ROOT)} 缺「合成对端」标注")
    if "非第二台真机" not in text:
        errs.append(f"{HA_AUDIT.relative_to(ROOT)} 缺「非第二台真机」标注")
    return errs


def scan_coverage_claims(files: list[tuple[str, str]]) -> list[str]:
    """R-20014f18：不得声称 IPv6 / 多 LAN / 访客网例外策略已覆盖。"""
    return scan_claim_docs(files, COVER_CLAIM_RE)


def scan_wifi_claims(files: list[tuple[str, str]]) -> list[str]:
    """R-1aace541：不得把 hwsim 验收写成物理无线网卡已验证。"""
    return scan_claim_docs(files, WIFI_CLAIM_RE)


def check_wifi_audit_labels(text: str) -> list[str]:
    """R-1aace541：无线验收记录必须明标「hwsim 模拟」「非物理射频」。"""
    errs: list[str] = []
    if "hwsim 模拟" not in text:
        errs.append(f"{WIFI_AUDIT.relative_to(ROOT)} 缺「hwsim 模拟」标注")
    if "非物理射频" not in text:
        errs.append(f"{WIFI_AUDIT.relative_to(ROOT)} 缺「非物理射频」标注")
    return errs


def scan_ups_claims(files: list[tuple[str, str]]) -> list[str]:
    """R-bf500b06：不得声称 UPS 在线/正样本已实测或验收通过。"""
    return scan_claim_docs(files, UPS_FAKE_CLAIM_RE)


def scan_fake_ups(files: list[tuple[str, str]]) -> list[str]:
    """R-bf500b06：代码/脚本/配置里不得出现 NUT dummy-ups 伪造在线 UPS。"""
    errs: list[str] = []
    for rel, text in files:
        m = re.search(r"dummy[-_]ups", text, re.I)
        if m:
            errs.append(f"{rel} 出现 {m.group(0)}（禁止用 dummy-ups 伪造在线 UPS）")
    return errs


FAKE_UPS_SUFFIXES = {
    ".rs", ".ts", ".vue", ".js", ".mjs", ".cjs", ".py", ".sh", ".ps1",
    ".toml", ".yaml", ".yml", ".json", ".conf", ".service", ".nft", ".c", ".h",
}
FAKE_UPS_SKIP_DIRS = {".git", "target", "node_modules", "docs", "dist"}


def fake_ups_files() -> list[tuple[str, str]]:
    """扫描纳入版本控制的代码/脚本/配置（docs 与规则/更新日志不算可运行面）。"""
    out: list[tuple[str, str]] = []
    rels: list[str] = []
    try:
        raw = subprocess.run(
            ["git", "-C", str(ROOT), "ls-files", "-z"],
            capture_output=True, check=True,
        ).stdout.decode("utf-8", "ignore")
        rels = [r for r in raw.split("\0") if r]
    except Exception:
        rels = []
    if rels:
        for rel in rels:
            pp = Path(rel)
            if pp.suffix not in FAKE_UPS_SUFFIXES:
                continue
            if rel == "scripts/check_rule_static.py":
                continue
            if any(part in FAKE_UPS_SKIP_DIRS for part in pp.parts):
                continue
            fp = ROOT / rel
            if fp.is_file():
                out.append((rel, fp.read_text(encoding="utf-8", errors="ignore")))
        return out
    for fp in ROOT.rglob("*"):
        if not fp.is_file() or fp.suffix not in FAKE_UPS_SUFFIXES:
            continue
        rel = fp.relative_to(ROOT).as_posix()
        if rel == "scripts/check_rule_static.py":
            continue
        if any(part in FAKE_UPS_SKIP_DIRS for part in fp.relative_to(ROOT).parts):
            continue
        out.append((rel, fp.read_text(encoding="utf-8", errors="ignore")))
    return out


def scan_carrier_reset_claims(files: list[tuple[str, str]]) -> list[str]:
    """R-2d04028a：内核 carrier_changes 会保留累计值，不得声称测试后已归零。"""
    return scan_claim_docs(files, CARRIER_RESET_CLAIM_RE)


def check_link_diag_history_contract(text: str) -> list[str]:
    """R-2d04028a：15 秒轮询、每个接口每轮最多一条观察事件、事件结构保留累计值。"""
    errs: list[str] = []
    if "const POLL_SECS: u64 = 15;" not in text:
        errs.append("link_diag.rs 轮询间隔不是 15 秒（POLL_SECS 应为 15）")
    if "Duration::from_secs(POLL_SECS)" not in text:
        errs.append("link_diag.rs 轮询循环没有使用 POLL_SECS")
    loop = re.search(
        r"for iface in &interfaces \{\s*if let Some\(transition\) = inner\.tracked\.get.*?"
        r"inner\.events\.push\(LinkCarrierEvent \{",
        text,
        re.S,
    )
    if not loop:
        errs.append("link_diag.rs 未按接口每轮最多记录一条观察事件的循环结构")
    if text.count("inner.events.push(LinkCarrierEvent {") != 1:
        errs.append("link_diag.rs 观察事件 push 点应只有 1 处（多入口绕开合并/窗口上限）")
    return errs


def check_link_history_release_contract(
    release_text: str, deploy_text: str, helper_text: str
) -> list[str]:
    """R-2d04028a：发布/部署前必须过 carrier 历史闸，脏历史拒绝并给出清理重启命令。"""
    errs: list[str] = []
    release_code = "\n".join(
        line for line in release_text.splitlines() if not line.lstrip().startswith("#"))
    deploy_code = "\n".join(
        line for line in deploy_text.splitlines() if not line.lstrip().startswith("#"))
    if not re.search(r"^check_link_diag_history\(\)\s*\{", release_text, re.M):
        errs.append("release_220.sh 缺 check_link_diag_history 函数定义")
    call = re.search(r"(?m)^\s*check_link_diag_history\s+\|\|", release_code)
    if not call:
        errs.append("release_220.sh 未在发布主流程调用 check_link_diag_history")
    elif "ci_local.sh" in release_code and call.start() > release_code.index("ci_local.sh"):
        errs.append("release_220.sh 的 carrier 历史检查必须在门禁/构建之前")
    if "scripts/check_link_diag_history.sh" not in release_code:
        errs.append("release_220.sh 未调用 scripts/check_link_diag_history.sh")
    if "scripts/check_link_diag_history.sh" not in deploy_code:
        errs.append("deploy_220.sh 未在部署前调用 scripts/check_link_diag_history.sh")
    if "LINK_HISTORY_MODE" not in deploy_code or "no-restart" not in deploy_code:
        errs.append("deploy_220.sh 未区分 restart / no-restart 模式")
    for needle, label in (
        ("OSTIUM_LINK_HISTORY_EXISTS", "远端 history.json 探测"),
        ("rm -f /root/.ostium/link-diagnostics/history.json", "不可逆清理命令"),
        ("systemctl restart ostium", "重启命令"),
        ("--mode", "模式参数"),
    ):
        if needle not in helper_text:
            errs.append(f"check_link_diag_history.sh 缺「{label}」")
    return errs


def scan_physical_link_claims(files: list[tuple[str, str]]) -> list[str]:
    """R-da59ad7a：不得声称 virtio/admin down 的现场是真实物理网卡插拔已验证。"""
    return scan_claim_docs(files, PHYSICAL_LINK_CLAIM_RE)



def check_wsl_disk_guard_contract(text: str) -> list[str]:
    """R-a39a388c：vhdx 回收走 diskpart attach readonly → compact → detach，不走 wsl --manage --compact。"""
    errs: list[str] = []
    code = "\n".join(
        line for line in text.splitlines() if not line.lstrip().startswith("#"))
    needles = [
        ("select vdisk file=", "select vdisk file="),
        ('"attach vdisk readonly"', "attach vdisk readonly"),
        ('"compact vdisk"', "compact vdisk"),
        ('"detach vdisk"', "detach vdisk"),
        ("& diskpart.exe /s", "diskpart.exe /s"),
    ]
    missing = [label for needle, label in needles if needle not in code]
    for label in missing:
        errs.append(f"wsl_disk_guard.ps1 缺「{label}」")
    if not missing:
        positions = [code.index(needle) for needle, _ in needles]
        if positions != sorted(positions):
            errs.append("wsl_disk_guard.ps1 diskpart 顺序必须为 select vdisk → attach readonly → compact → detach")
    if re.search(r"wsl(?:\.exe)?\s+--manage\b[^\n]*--compact", code):
        errs.append("wsl_disk_guard.ps1 仍走 wsl --manage --compact（该路径实测为空操作）")
    call = "Invoke-DiskPartCompact -Path $VhdPath"
    if call not in code:
        errs.append("wsl_disk_guard.ps1 未调用 Invoke-DiskPartCompact")
    elif "wsl --shutdown" not in code or code.index("wsl --shutdown") > code.index(call):
        errs.append("wsl_disk_guard.ps1 必须先在 compact 前 wsl --shutdown 释放 vhdx 占用")
    return errs

def check_progress_single_source(files: list[tuple[str, str]]) -> list[str]:
    """R-a2460268：应用路线进度只写 docs/design/PROGRESS.md §1.2，不另起 Wave 进度表。"""
    errs: list[str] = []
    by_rel = dict(files)
    progress = by_rel.get("docs/design/PROGRESS.md")
    if progress is None:
        return ["缺 docs/design/PROGRESS.md：应用路线进度表判不了"]
    if "## 1.2 应用路线状态（唯一应用进度表）" not in progress:
        errs.append("PROGRESS.md 缺「## 1.2 应用路线状态（唯一应用进度表）」")
    if "Wave tag 规则" not in progress:
        errs.append("PROGRESS.md §1.2 缺 Wave tag 规则")
    if not any(line.lstrip().startswith("| Wave") for line in progress.splitlines()):
        errs.append("PROGRESS.md §1.2 缺 Wave 进度表")
    for rel, text in files:
        if rel == "docs/design/PROGRESS.md":
            continue
        for lineno, line in enumerate(text.splitlines(), 1):
            if line.lstrip().startswith("| Wave"):
                errs.append(f"{rel}:{lineno} 另起了 Wave 进度表（只允许 PROGRESS.md §1.2）")
    return errs


def check_wave_tag_types(tag_output: str) -> list[str]:
    """R-a2460268：wave-N 必须是 annotated tag 且从 wave-0 连续。"""
    errs: list[str] = []
    rows = [line.strip() for line in tag_output.splitlines() if line.strip()]
    if not rows:
        return ["没有 wave-* tag：Wave 收口必须打 annotated tag"]
    nums: list[int] = []
    for row in rows:
        parts = row.split()
        if len(parts) != 2 or parts[1] != "tag":
            errs.append(f"tag {row} 不是 annotated tag（wave-N 必须 annotated）")
            continue
        m = re.fullmatch(r"wave-(\d+)", parts[0])
        if not m:
            errs.append(f"tag 名不符合 wave-N：{parts[0]}")
            continue
        nums.append(int(m.group(1)))
    if nums and sorted(nums) != list(range(len(nums))):
        errs.append("wave-N tag 编号必须从 wave-0 连续、不跳号")
    return errs


def wave_tag_list() -> str:
    # 构建副本（~/landscape-build）没有 .git；ci_local.sh 重定位前把原仓库路径塞进
    # OSTIUM_REPO_ROOT，在副本里也能读到真实 tag 列表。CI 的 rule-gates job 用
    # fetch-depth: 0 检出完整 tag。
    repo = os.environ.get("OSTIUM_REPO_ROOT") or str(ROOT)
    try:
        return subprocess.run(
            ["git", "-C", repo, "for-each-ref",
             "--format=%(refname:short) %(objecttype)", "refs/tags/wave-*"],
            capture_output=True, text=True, encoding="utf-8", errors="ignore", check=True,
        ).stdout
    except Exception:
        return ""


def doc_claim_files() -> list[tuple[str, str]]:
    out: list[tuple[str, str]] = []
    cl = ROOT / "CHANGELOG.md"
    if cl.is_file():
        out.append(("CHANGELOG.md", cl.read_text(encoding="utf-8", errors="ignore")))
    docs = ROOT / "docs"
    if docs.is_dir():
        for f in sorted(docs.rglob("*")):
            if f.suffix not in {".md", ".html"} or not f.is_file():
                continue
            if "node_modules" in f.parts:
                continue
            out.append((f.relative_to(ROOT).as_posix(), f.read_text(encoding="utf-8", errors="ignore")))
    return out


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

        mirror_good = (
            "pub fn set_device_guard_blocked_macs(paths: &P, macs: &[[u8; 6]]) -> Result<(), String> {\n"
            "    loop {\n"
            "        let ret = unsafe { libbpf_sys::bpf_map_get_next_id(id, &mut next) };\n"
            "    }\n"
            "    if let Ok(map) = libbpf_rs::MapHandle::from_map_id(id)\n"
            '        && map.name().to_string_lossy().starts_with("device_guard_bl")\n'
            "        && map.key_size() == 6\n"
            "        && map.value_size() == 1\n"
            "    {\n"
            "    }\n"
            "}\n"
        )
        expect("device_guard_mirror", check_device_guard_mirror(mirror_good), False)
        expect("device_guard_mirror", check_device_guard_mirror(""), True)
        expect(
            "device_guard_mirror",
            check_device_guard_mirror(mirror_good.replace("bpf_map_get_next_id", "bpf_map_get_fd_by_id")),
            True,
        )
        expect(
            "device_guard_mirror",
            check_device_guard_mirror(
                mirror_good.replace('starts_with("device_guard_bl")', 'starts_with("device_guard")')
            ),
            True,
        )

        tc_good = (
            '#include "route/device_guard.h"\n'
            "    if (unlikely(device_guard_mac_blocked(skb))) {\n"
            "        return TC_ACT_SHOT;\n"
            "    }\n"
            "    if (unlikely(device_guard_mac_blocked(skb))) {\n"
            "        return TC_ACT_SHOT;\n"
            "    }\n"
        )
        apply_good = (
            "fn render_nft_script(targets: &T) -> String {\n"
            '    script.push_str("add set inet T blocked_mac { type ether_addr; }\\n");\n'
            '    script.push_str("add rule inet T forward ether saddr @blocked_mac drop\\n");\n'
            "}\n"
            "async fn apply_active(&self) -> Result<(), E> {\n"
            "    let script = render_nft_script(&targets);\n"
            "    let ebpf_result = landscape_ebpf::maps::route::set_device_guard_blocked_macs(&p, &m);\n"
            "}\n"
        )
        expect("device_guard_authority", check_device_guard_authority(tc_good, apply_good), False)
        expect("device_guard_authority", check_device_guard_authority("", apply_good), True)
        expect(
            "device_guard_authority",
            check_device_guard_authority(
                tc_good, apply_good.replace("set_device_guard_blocked_macs(&p, &m)", "nft_only()")
            ),
            True,
        )
        expect(
            "device_guard_authority",
            check_device_guard_authority(
                tc_good,
                apply_good.replace("forward ether saddr @blocked_mac drop", "drop"),
            ),
            True,
        )

        ts_good = (
            '    let Some(raw) = ts_json(&["status", "--json"]).await else {\n'
            '        return blank("Unreachable", "读不到");\n'
            "    };\n"
            '    let tailnets = ts_json(&["switch", "--list", "--json"]).await;\n'
            '            "online": ts_bool(p, "Online"),\n'
        )
        expect("tailscale_online", check_tailscale_online_from_cli(ts_good), False)
        expect(
            "tailscale_online",
            check_tailscale_online_from_cli(ts_good.replace('ts_bool(p, "Online")', "true")),
            True,
        )
        expect(
            "tailscale_online",
            check_tailscale_online_from_cli(ts_good + '            "online": true,\n'),
            True,
        )
        expect("tailscale_online", check_tailscale_online_from_cli('blank("Unreachable"'), True)

        portal_good = (
            "pub struct PortalApp {\n"
            "    pub mode: String,\n"
            "    pub upstream_bind: String,\n"
            "}\n"
            "pub struct PortalAppView {\n"
            "    pub app: PortalApp,\n"
            "    pub upstream_open: bool,\n"
            "}\n"
            "async fn upstream_open(port: u16) -> bool {\n"
            "    tokio::time::timeout(Duration::from_millis(600), TcpStream::connect(&addr))\n"
            "        .await.is_some()\n"
            "}\n"
            "pub async fn portal_ticket(Path(id): Path<String>) -> Response {\n"
            '    if app.mode != "proxy" {\n'
            "        return bad();\n"
            "    }\n"
            "    let ticket = issue_ticket(&id).await;\n"
            "}\n"
            "async fn proxy_portal(path: P, req: R) -> Response {\n"
            '    if app.mode != "proxy" {\n'
            "        return bad();\n"
            "    }\n"
            "}\n"
            "fn normalize_app(mut app: PortalApp) -> Result<PortalApp, String> {\n"
            '    if app.mode != "proxy" && app.mode != "direct" { return Err("mode".into()); }\n'
            '    if app.upstream_bind != "loopback" && app.upstream_bind != "lan" { return Err("bind".into()); }\n'
            '    if app.upstream_bind == "loopback" && app.mode == "direct" { return Err("127.0.0.1".into()); }\n'
            "    Ok(app)\n"
            "}\n"
            "pub async fn create_portal_app(Json(input): Json<PortalApp>) -> Response {\n"
            "    let candidate = normalize_app(input);\n"
            "}\n"
            "pub async fn update_portal_app(Path(id): Path<String>, Json(input): Json<PortalApp>) -> Response {\n"
            "    let candidate = apply_update_identity(&id, input);\n"
            "}\n"
        )
        portal_web_good = {
            "api/portal.ts": (
                'export interface PortalApp { upstream_bind: "loopback" | "lan"; }\n'
                'export interface PortalAppInput { upstream_bind: "loopback" | "lan"; }\n'
            ),
            "views/Portal.vue": (
                'disabled: form.upstream_bind === "loopback",\n'
                'if (value === "loopback" && form.mode === "direct") form.mode = "proxy";\n'
                "upstream_bind: form.upstream_bind,\n"
                'form.upstream_bind = app.upstream_bind ?? "lan";\n'
                '{{ t("portal.field_upstream_bind") }}\n'
            ),
            "i18n/zh/portal/index.ts": "field_upstream_bind bind_loopback bind_lan",
            "i18n/en/portal/index.ts": "field_upstream_bind bind_loopback bind_lan",
        }
        expect("portal_direct_health", check_portal_direct_health(portal_good, portal_web_good), False)
        expect(
            "portal_direct_health",
            check_portal_direct_health(portal_good.replace("upstream_open: bool", "healthy: bool"), portal_web_good),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good.replace(
                    '    if app.mode != "proxy" {\n'
                    "        return bad();\n"
                    "    }\n"
                    "    let ticket = issue_ticket(&id).await;\n",
                    '    let ticket = issue_ticket(&id).await;\n'
                    '    if app.mode != "proxy" {\n'
                    "        return bad();\n"
                    "    }\n",
                ),
                portal_web_good,
            ),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good.replace(
                    'async fn proxy_portal(path: P, req: R) -> Response {\n'
                    '    if app.mode != "proxy" {\n'
                    "        return bad();\n"
                    "    }\n",
                    "async fn proxy_portal(path: P, req: R) -> Response {\n",
                ),
                portal_web_good,
            ),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good.replace("    pub upstream_bind: String,\n", ""),
                portal_web_good,
            ),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good.replace(
                    '    if app.upstream_bind == "loopback" && app.mode == "direct" { return Err("127.0.0.1".into()); }\n',
                    "",
                ),
                portal_web_good,
            ),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good.replace("    let candidate = normalize_app(input);\n", ""),
                portal_web_good,
            ),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good,
                {**portal_web_good, "views/Portal.vue": portal_web_good["views/Portal.vue"].replace(
                    'disabled: form.upstream_bind === "loopback",\n', ""
                )},
            ),
            True,
        )
        expect(
            "portal_direct_health",
            check_portal_direct_health(
                portal_good,
                {**portal_web_good, "api/portal.ts": portal_web_good["api/portal.ts"].replace(
                    'upstream_bind: "loopback" | "lan";', "", 1
                ).replace('upstream_bind: "loopback" | "lan";', "")},
            ),
            True,
        )

        main_good = (
            "    // /api/v1 — all authenticated HTTP routes (Bearer token)\n"
            "    let v1_route = Router::new()\n"
            '        .nest("/platform", platform_router)\n'
            "        .route_layer(mw);\n"
            "    // /api/ws — WebSocket routes\n"
        )
        svc_good = (
            '    let running = run_timeout("systemctl", &["is-active", unit], 10);\n'
            '    let installed = run_timeout("dpkg-query", &["-W", "-f=${Status}", pkg], 10);\n'
            '    let want = "install ok installed";\n'
            "pub async fn uninstall_service(Path(id): Path<String>) -> ApiResult {\n"
            '    let script = format!("DEBIAN_FRONTEND=noninteractive apt-get remove -y {}", p.package);\n'
            '    ok(json!({ "kept": p.data_dirs }))\n'
            "}\n"
        )
        compose_good = 'match run_tool(t, &name, &file, &["ps", "--format", "json"]).await {\n}\n'
        backup_good = (
            "    let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);\n"
            '    run_timeout("sha256sum", &[&f], 60).await;\n'
        )
        webui_good = {
            "api/platform.ts": 'axios.create({ baseURL: "/api/v1/platform", timeout: 1 });\n',
            "api/platformAdguard.ts": 'axios.create({ baseURL: "/api/v1/platform/adguard" });\n',
            "api/platformFail2ban.ts": 'axios.create({ baseURL: "/api/v1/platform/fail2ban" });\n',
            "api/platformMosquitto.ts": 'axios.create({ baseURL: "/api/v1/platform/mosquitto" });\n',
            "api/portal.ts": 'axios.create({ baseURL: "/api/v1/platform/portal" });\n',
            "components/platform/ComposeWorkloadsCard.vue": (
                '<n-popconfirm @positive-click="() => remove(item)">\n</n-popconfirm>\n'
            ),
            "components/platform/AppDataBackupCard.vue": (
                '<n-popconfirm @positive-click="restore(current, file)">\n</n-popconfirm>\n'
            ),
        }
        expect(
            "platform_scope",
            check_platform_scope(main_good, svc_good, compose_good, backup_good, webui_good),
            False,
        )
        expect(
            "platform_scope",
            check_platform_scope(
                main_good.replace('.nest("/platform", platform_router)', ""),
                svc_good,
                compose_good,
                backup_good,
                webui_good,
            ),
            True,
        )
        expect(
            "platform_scope",
            check_platform_scope(
                main_good,
                svc_good.replace("apt-get remove", "apt-get purge"),
                compose_good,
                backup_good,
                webui_good,
            ),
            True,
        )
        expect(
            "platform_scope",
            check_platform_scope(
                main_good,
                svc_good,
                compose_good,
                backup_good,
                {**webui_good, "views/About.vue": 'fetch("/api/v1/platform/backups")\n'},
            ),
            True,
        )
        expect(
            "platform_scope",
            check_platform_scope(
                main_good,
                svc_good,
                compose_good,
                backup_good,
                {
                    **webui_good,
                    "components/platform/AppDataBackupCard.vue": (
                        '<n-button @click="restore(current, file)">恢复</n-button>\n'
                    ),
                },
            ),
            True,
        )

        ad_good = (
            '    "dns:\\n  cache_size: 0\\n"\n'
            '    let url = format!("http://127.0.0.1:{WEB_PORT}/control/cache/clear");\n'
            "pub async fn clear_cache(reason: &str) {\n"
            "    let (running, _) = unit_state().await;\n"
            '    tracing::warn!(reason, "清理失败只记日志");\n'
            "}\n"
        )
        wiring_good = (
            "async fn apply_scope_switch(state: &S) -> ApiResult<Json<Value>> {\n"
            '    crate::platform::adguard::clear_cache("scope-switch").await;\n'
            "}\n"
        )
        failover_good = (
            "    if should_apply_selection {\n"
            '        crate::platform::adguard::clear_cache("wan-failover").await;\n'
            "    }\n"
            "    check_egress_route(app, applied, now).await;\n"
        )
        expect("adguard_cache_clear", check_adguard_cache_clear(ad_good, wiring_good, failover_good), False)
        expect(
            "adguard_cache_clear",
            check_adguard_cache_clear(
                ad_good.replace("cache_size: 0", "cache_size: 4096"), wiring_good, failover_good
            ),
            True,
        )
        expect(
            "adguard_cache_clear",
            check_adguard_cache_clear(
                ad_good.replace("tracing::warn!", "let _ ="), wiring_good, failover_good
            ),
            True,
        )
        expect(
            "adguard_cache_clear",
            check_adguard_cache_clear(
                ad_good, wiring_good.replace("clear_cache(", "noop("), failover_good
            ),
            True,
        )
        expect(
            "adguard_cache_clear",
            check_adguard_cache_clear(
                ad_good, wiring_good, failover_good.replace("clear_cache(", "noop(")
            ),
            True,
        )

        (Path(td2.name) / "ostium" / "target").mkdir(parents=True)
        expect("build_copy", check_build_copy(Path(td2.name)), True)
        (Path(td2.name) / "ostium" / "target").rmdir()
        expect("build_copy", check_build_copy(Path(td2.name)), False)
        expect("dual_claim_positive", scan_dual_machine_claims(
            [("c.md", "验收通过：双机已验证可接管")]), True)
        expect("dual_claim_negated", scan_dual_machine_claims(
            [("c.md", "不得表述为「双机已验证」")]), False)
        expect("ha_label_missing", check_ha_audit_labels("全部为合成对端"), True)
        expect("ha_label_ok", check_ha_audit_labels("全部为合成对端，非第二台真机"), False)
        expect("cover_claim_positive", scan_coverage_claims(
            [("d.md", "验收记录：IPv6 已覆盖")]), True)
        expect("cover_claim_negated", scan_coverage_claims(
            [("d.md", "IPv6 未纳入，验收不得声称已覆盖")]), False)
        expect("wifi_claim_positive", scan_wifi_claims(
            [("w.md", "验收通过：物理无线网卡已验证")]), True)
        expect("wifi_claim_negated", scan_wifi_claims(
            [("w.md", "不得写成物理无线网卡已验证")]), False)
        expect("wifi_label_missing", check_wifi_audit_labels("仅写 mac80211_hwsim"), True)
        expect("wifi_label_ok", check_wifi_audit_labels("hwsim 模拟、非物理射频"), False)
        expect("fake_ups_usage", scan_fake_ups(
            [("ups.conf", "[ups]\ndriver = dummy-ups")]), True)
        expect("fake_ups_clean", scan_fake_ups(
            [("power_health.rs", "let state = read_upsc();")]), False)
        expect("ups_claim_positive", scan_ups_claims(
            [("u.md", "UPS 正样本已验证")]), True)
        expect("ups_claim_negated", scan_ups_claims(
            [("u.md", "UPS 正样本未实测，不得声称已验收")]), False)
        expect("physical_link_claim_positive", scan_physical_link_claims(
            [("p.md", "真实网线插拔已验证")]), True)
        expect("physical_link_claim_negated", scan_physical_link_claims(
            [("p.md", "E3.1 真实网线插拔阻塞，admin down 明确不是物理插拔")]), False)
        expect("carrier_reset_claim_positive", scan_carrier_reset_claims(
            [("r.md", "测试后 carrier_changes 已归零")]), True)
        expect("carrier_reset_claim_negated", scan_carrier_reset_claims(
            [("r.md", "内核 carrier_changes 会保留累计值，不能声称已归零")]), False)
        ld_good = (
            "const POLL_SECS: u64 = 15;\n"
            "tokio::time::sleep(Duration::from_secs(POLL_SECS)).await;\n"
            "for iface in &interfaces {\n"
            "    if let Some(transition) = inner.tracked.get(&iface.name).and_then(|prev| {\n"
            "        detect_transition(prev.carrier, iface.carrier)\n"
            "    }) {\n"
            "        inner.events.push(LinkCarrierEvent {\n"
            "            carrier_changes: iface.stats.carrier_changes,\n"
            "        });\n"
            "    }\n"
            "}\n"
        )
        expect("link_diag_history_contract", check_link_diag_history_contract(ld_good), False)
        expect("link_diag_history_contract_interval", check_link_diag_history_contract(
            ld_good.replace("POLL_SECS: u64 = 15", "POLL_SECS: u64 = 30")), True)
        expect("link_diag_history_contract_merge", check_link_diag_history_contract(
            ld_good.replace("if let Some(transition) = inner.tracked.get", "if true")
        ), True)
        wg_good = (
            'function Invoke-DiskPartCompact {\n'
            '    $lines = @(\n'
            '        "select vdisk file=`"$Path`""\n'
            '        "attach vdisk readonly"\n'
            '        "compact vdisk"\n'
            '        "detach vdisk"\n'
            '    )\n'
            '    & diskpart.exe /s $dp\n'
            '}\n'
            'wsl --shutdown\n'
            'Invoke-DiskPartCompact -Path $VhdPath\n'
        )
        expect("wsl_guard_diskpart", check_wsl_disk_guard_contract(wg_good), False)
        expect("wsl_guard_order", check_wsl_disk_guard_contract(
            wg_good.replace('        "compact vdisk"\n        "detach vdisk"', '        "detach vdisk"\n        "compact vdisk"')
        ), True)
        expect("wsl_guard_old_manage", check_wsl_disk_guard_contract(
            wg_good + "\nwsl.exe --manage $Distro --compact\n"
        ), True)
        prog_good = (
            "## 1.2 应用路线状态（唯一应用进度表）\n"
            "Wave tag 规则\n"
            "| Wave 0 | x |\n"
        )
        expect("progress_single_source", check_progress_single_source(
            [("docs/design/PROGRESS.md", prog_good)]), False)
        expect("progress_duplicate_table", check_progress_single_source(
            [("docs/design/PROGRESS.md", prog_good), ("docs/design/x.md", "| Wave 0 | x |\n")]), True)
        expect("progress_missing_heading", check_progress_single_source(
            [("docs/design/PROGRESS.md", "| Wave 0 | x |\n")]), True)
        expect("wave_tags_annotated", check_wave_tag_types("wave-0 tag\nwave-1 tag\n"), False)
        expect("wave_tags_lightweight", check_wave_tag_types("wave-0 tag\nwave-1 commit\n"), True)
        lh_rel = (
            "check_link_diag_history() {\n"
            "    bash \"${ROOT}/scripts/check_link_diag_history.sh\" --mode \"${mode}\"\n"
            "}\n"
            "check_link_diag_history || exit 1\n"
            "bash scripts/ci_local.sh --strict\n"
        )
        lh_dep = (
            "LINK_HISTORY_MODE=\"restart\"\n"
            "[[ \"${WEB_ONLY}\" -eq 1 ]] && LINK_HISTORY_MODE=\"no-restart\"\n"
            "bash \"${ROOT}/scripts/check_link_diag_history.sh\" --mode \"${LINK_HISTORY_MODE}\"\n"
        )
        lh_help = (
            "OSTIUM_LINK_HISTORY_EXISTS\n"
            "--mode restart no-restart\n"
            "rm -f /root/.ostium/link-diagnostics/history.json\n"
            "systemctl restart ostium\n"
        )
        expect("link_history_release_ok", check_link_history_release_contract(lh_rel, lh_dep, lh_help), False)
        expect("link_history_release_no_call", check_link_history_release_contract(
            lh_rel.replace("check_link_diag_history || exit 1\n", ""), lh_dep, lh_help), True)
        expect("link_history_release_after_gate", check_link_history_release_contract(
            "bash scripts/ci_local.sh --strict\n" + lh_rel, lh_dep, lh_help), True)
        expect("link_history_deploy_no_guard", check_link_history_release_contract(
            lh_rel, "WEB_ONLY=0\n", lh_help), True)
        expect("link_history_helper_no_clean", check_link_history_release_contract(
            lh_rel, lh_dep, lh_help.replace("rm -f /root/.ostium/link-diagnostics/history.json\n", "")), True)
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
            )
            + (
                check_device_guard_mirror(DEVICE_GUARD_MIRROR.read_text(encoding="utf-8"))
                if DEVICE_GUARD_MIRROR.is_file()
                else ["缺 landscape-ebpf/src/maps/route/wan.rs：镜像腿判不了"]
            ),
        )

    def need(*paths: Path) -> bool:
        ok = True
        for p in paths:
            if not p.is_file():
                fails.append(f"缺文件：{p.relative_to(ROOT)}")
                ok = False
        return ok

    if need(DEVICE_GUARD_TC, DEVICE_GUARD_APPLY):
        report("R-df03920f", check_device_guard_authority(
            DEVICE_GUARD_TC.read_text(encoding="utf-8"),
            DEVICE_GUARD_APPLY.read_text(encoding="utf-8"),
        ))
    if need(TS_RUNTIME):
        report("R-50af201c", check_tailscale_online_from_cli(
            TS_RUNTIME.read_text(encoding="utf-8")))
    webui = {
        p.relative_to(WEBUI_SRC).as_posix(): p.read_text(encoding="utf-8", errors="ignore")
        for p in WEBUI_SRC.rglob("*")
        if p.suffix in {".ts", ".vue"} and "node_modules" not in p.parts
    }
    if need(PORTAL):
        report("R-dbdae0cc", check_portal_direct_health(
            PORTAL.read_text(encoding="utf-8"), webui))
    if need(MAIN_RS, PLATFORM / "services.rs", PLATFORM / "compose.rs", PLATFORM / "backup.rs"):
        report("R-fd5a7dcc", check_platform_scope(
            MAIN_RS.read_text(encoding="utf-8"),
            (PLATFORM / "services.rs").read_text(encoding="utf-8"),
            (PLATFORM / "compose.rs").read_text(encoding="utf-8"),
            (PLATFORM / "backup.rs").read_text(encoding="utf-8"),
            webui,
        ))
    if need(ADGUARD, WIRING, WAN_FAILOVER):
        report("R-98432ae6", check_adguard_cache_clear(
            ADGUARD.read_text(encoding="utf-8"),
            WIRING.read_text(encoding="utf-8"),
            WAN_FAILOVER.read_text(encoding="utf-8"),
        ))
    claim_files = doc_claim_files()
    report("R-3447fc47", scan_dual_machine_claims(claim_files) + (
        check_ha_audit_labels(HA_AUDIT.read_text(encoding="utf-8", errors="ignore"))
        if HA_AUDIT.is_file() else ["缺 docs/design/audit-2026-12-27-m5/README.md：合成对端标注判不了"]))
    report("R-20014f18", scan_coverage_claims(claim_files))
    if WIFI_AUDIT.is_file():
        report("R-1aace541", scan_wifi_claims(claim_files) + check_wifi_audit_labels(
            WIFI_AUDIT.read_text(encoding="utf-8", errors="ignore")))
    else:
        report("R-1aace541", ["缺 docs/design/audit-2026-12-22-f3/README.md：无线验收标注判不了"])
    report("R-bf500b06", scan_fake_ups(fake_ups_files()) + scan_ups_claims(claim_files))
    report("R-da59ad7a", scan_physical_link_claims(claim_files))
    if LINK_DIAG.is_file():
        link_errs = check_link_diag_history_contract(
            LINK_DIAG.read_text(encoding="utf-8", errors="ignore")) + scan_carrier_reset_claims(claim_files)
        if RELEASE.is_file() and DEPLOY_220.is_file() and LINK_HISTORY_GUARD.is_file():
            link_errs += check_link_history_release_contract(
                RELEASE.read_text(encoding="utf-8", errors="ignore"),
                DEPLOY_220.read_text(encoding="utf-8", errors="ignore"),
                LINK_HISTORY_GUARD.read_text(encoding="utf-8", errors="ignore"),
            )
        else:
            link_errs.append("缺 release_220.sh / deploy_220.sh / check_link_diag_history.sh：发布前历史闸判不了")
        report("R-2d04028a", link_errs)
    else:
        report("R-2d04028a", ["缺 landscape-webserver/src/system/link_diag.rs：轮询/历史判不了"])
    if WSL_GUARD.is_file():
        report("R-a39a388c", check_wsl_disk_guard_contract(
            WSL_GUARD.read_text(encoding="utf-8", errors="ignore")))
    else:
        report("R-a39a388c", ["缺 scripts/wsl_disk_guard.ps1：diskpart 回收契约判不了"])
    md_claim_files = [(rel, text) for rel, text in claim_files if rel.endswith(".md")]
    report("R-a2460268", check_progress_single_source(md_claim_files) + check_wave_tag_types(wave_tag_list()))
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
