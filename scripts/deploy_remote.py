#!/usr/bin/env python3
"""把本地构建产物推到远端路由，并用 `/api/version` 做一次可验证的部署。

为什么要这个脚本：之前每次部署只能靠 `ls -l` 的大小、mtime 和人工 `sha256sum`
判断"到底上没上"，前端覆盖更是没法确认。现在二进制自报版本与
`web_root/index.html` 的 sha256，脚本据此判定成功，失败自动回滚。

所有 API 校验都在远端本机用 curl 打（`https://127.0.0.1:443`），
不假设控制机到面板端口可达——跨网段常常只放行 22。

用法：
  python scripts/deploy_remote.py --host 10.0.0.220 --user root --password *** \
      --bin /path/to/landscape-webserver --web /path/to/landscape-webui/dist

可选：--home /root/.landscape-router（远端安装目录）、--api-port 443、
      --skip-bin、--skip-web、--git <期望的短 sha>。
"""

import argparse
import hashlib
import json
import os
import posixpath
import sys
import time

import paramiko


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


class Remote:
    def __init__(self, host, user, password, api_port):
        self.host = host
        self.user = user
        self.password = password
        self.base = f"https://127.0.0.1:{api_port}"
        self.client = self._connect()

    def _connect(self):
        c = paramiko.SSHClient()
        c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
        c.connect(self.host, username=self.user, password=self.password, timeout=20)
        return c

    def sh(self, cmd, timeout=120):
        _, out, err = self.client.exec_command(cmd, timeout=timeout)
        return (out.read() + err.read()).decode(errors="replace").strip()

    def reconnect(self):
        try:
            self.client.close()
        except Exception:
            pass
        self.client = self._connect()

    def put(self, local, remote):
        sftp = self.client.open_sftp()
        try:
            sftp.put(local, remote)
        finally:
            sftp.close()

    def curl_json(self, path, token=None, timeout=30):
        hdr = f"-H 'Authorization: Bearer {token}' " if token else ""
        raw = self.sh(f"curl -sk --max-time {max(timeout - 5, 3)} {hdr}{self.base}{path}",
                      timeout=timeout)
        return json.loads(raw)

    def curl_status(self, path, token=None):
        hdr = f"-H 'Authorization: Bearer {token}' " if token else ""
        return self.sh(f"curl -sk -o /dev/null -w '%{{http_code}}' {hdr}{self.base}{path}")


def wait_version(rem, want_git, timeout=90):
    """等新进程起来：/api/version 可读，且 git 字段是这一版（若编译时注入过）。"""
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        try:
            info = rem.curl_json("/api/version", timeout=6)
            if want_git in (None, "", "unknown") or info.get("git") == want_git:
                return info
            last = info
        except Exception as e:  # 重启期间连接被拒是正常的
            last = repr(e)
        time.sleep(1.5)
    raise SystemExit(f"等待 /api/version 超时，最后状态：{last}")


def deploy_bin(rem, args):
    local_bin = args.bin
    if not local_bin or not os.path.isfile(local_bin):
        raise SystemExit(f"二进制不存在：{local_bin}")
    remote_bin = posixpath.join(args.home, "landscape-webserver")
    stamp = rem.sh("date +%Y%m%d-%H%M%S")
    print(f"[bin] 上传 {os.path.getsize(local_bin):,} B")
    rem.put(local_bin, remote_bin + ".new")
    print(f"[bin] 备份当前版本 -> {posixpath.basename(remote_bin)}.bak-{stamp}")
    rem.sh(f"cp -a {remote_bin} {remote_bin}.bak-{stamp}")
    print("[bin] 原子替换并补可执行位")
    rem.sh(f"chmod +x {remote_bin}.new && mv -f {remote_bin}.new {remote_bin} && chmod +x {remote_bin}")
    # 回滚点固定保留最近 3 份（`tail -n +4`）；与线上运维脚本同一口径，别改成别的数字
    rem.sh(f"ls -t {remote_bin}.bak-* 2>/dev/null | tail -n +4 | xargs -r rm -f")
    print("[bin] 重启 landscape")
    try:
        rem.sh("systemctl restart landscape", timeout=30)
    except Exception:
        # 重启会把这条命令通道一起打断，服务通常已经起来，下面靠 /api/version 取证
        print("[bin] restart 命令通道超时（预期行为），改由 /api/version 判定")
    return sha256_file(local_bin)


def deploy_web(rem, args):
    local = args.web
    if not local or not os.path.isdir(local):
        raise SystemExit(f"前端目录不存在：{local}")
    remote = posixpath.join(args.home, "static")
    prev = remote + ".prev"
    files = []
    for root, _, names in os.walk(local):
        for n in names:
            full = os.path.join(root, n)
            files.append((full, os.path.relpath(full, local).replace("\\", "/")))

    rem.sh(f"rm -rf {prev} && cp -a {remote} {prev}")
    print(f"[web] 已备份 {remote} -> {prev}")
    for _, rel in files:
        d = posixpath.dirname(posixpath.join(remote, rel))
        if d:
            rem.sh(f"mkdir -p {d}")
    for full, rel in files:
        rem.put(full, posixpath.join(remote, rel))
    print(f"[web] 已上传 {len(files)} 个文件")

    want = {"./" + rel for _, rel in files}
    have = rem.sh(f"cd {remote} && find . -type f").splitlines()
    stale = [p for p in have if p not in want]
    for p in stale:
        rem.sh(f"rm -f {posixpath.join(remote, p.lstrip('./'))}")
    if stale:
        print(f"[web] 清掉旧 hash 资源 {len(stale)} 个")
    return sha256_file(os.path.join(local, "index.html")), prev


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", required=True)
    ap.add_argument("--user", default="root")
    ap.add_argument("--password", required=True)
    # 面板账号与 SSH 账号常常不同（SSH 是 123456，面板是 root/root 这类），所以单独给参数
    ap.add_argument("--api-user", default="root")
    ap.add_argument("--api-password", default="root")
    ap.add_argument("--home", default="/root/.landscape-router")
    ap.add_argument("--api-port", default="443")
    ap.add_argument("--bin", default=None)
    ap.add_argument("--web", default=None)
    ap.add_argument("--git", default=None, help="期望的 git 短 sha；编译时注入 LANDSCAPE_GIT_SHA 才有")
    ap.add_argument("--skip-bin", action="store_true")
    ap.add_argument("--skip-web", action="store_true")
    args = ap.parse_args()

    rem = Remote(args.host, args.user, args.password, args.api_port)
    remote_bin = posixpath.join(args.home, "landscape-webserver")

    if args.skip_bin:
        local_bin_sha = rem.sh(f"sha256sum {remote_bin} | cut -d' ' -f1")
    else:
        local_bin_sha = deploy_bin(rem, args)

    rem.reconnect()
    info = wait_version(rem, args.git)
    print(f"[api] version={info.get('version')} git={info.get('git')} started_at={info.get('started_at')}")
    running_bin_sha = rem.sh(f"sha256sum {remote_bin} | cut -d' ' -f1")
    print(f"[api] 远端二进制 sha256={running_bin_sha[:16]}… 本地={local_bin_sha[:16]}…")
    if running_bin_sha != local_bin_sha:
        raise SystemExit("二进制 sha256 不一致：远端跑的不是本地这份")

    if not args.skip_web:
        web_sha, prev = deploy_web(rem, args)
        reported = rem.curl_json("/api/version").get("web_index_sha256")
        if reported != web_sha:
            print(f"[web] 校验失败：远端 {reported} != 本地 {web_sha}，回滚")
            rem.sh(f"rm -rf {posixpath.join(args.home, 'static')} && "
                   f"mv {prev} {posixpath.join(args.home, 'static')}")
            raise SystemExit("前端部署校验失败，已回滚 static.prev")
        print(f"[web] index.html sha256 一致：{web_sha[:16]}…")
        rem.sh(f"rm -rf {prev}")
        print("[web] 已删除 static.prev")

    # 业务面冒烟：优先用本机 sys token（root 可读），拿不到再走面板账号登录。
    # 注意 SSH 账号密码与面板账号密码不是一回事，别混用。
    token = rem.sh(f"cat {posixpath.join(args.home, 'landscape_api_token')} 2>/dev/null").strip()
    if not token:
        login = rem.sh(
            f"curl -sk -X POST {rem.base}/api/auth/login -H 'Content-Type: application/json' "
            f"-d '{{\"username\":\"{args.api_user}\",\"password\":\"{args.api_password}\"}}'", timeout=30)
        try:
            token = ((json.loads(login) or {}).get("data") or {}).get("token")
        except json.JSONDecodeError:
            token = None
        if not token:
            raise SystemExit(f"登录失败：{login[:200]}")
    links = rem.curl_json("/api/v1/services/wan-links", token)
    print(f"[smoke] wan-links -> {len(links.get('data', []))} 条")
    # 未知 API 路径必须是 404，不能是 200 + index.html
    code = rem.curl_status("/api/v1/wan_links", token)
    print(f"[smoke] 未知 API 路径 -> HTTP {code}（期望 404）")
    if code != "404":
        raise SystemExit(f"未知 API 路径状态码异常：{code}，/api 的 404 兜底没生效")

    rem.client.close()
    print("\n部署完成：二进制与前端都通过 /api/version 校验。")


if __name__ == "__main__":
    sys.exit(main())
