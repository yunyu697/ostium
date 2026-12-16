#!/usr/bin/env python3
"""生成 Ostium 自更新清单并用 Ed25519 私钥签名。

签名 payload 必须与 `landscape-webserver/src/system/update.rs` 的
`signing_payload()` 完全一致，否则设备会拒绝安装。
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

ARCHES = ("x86_64", "aarch64")


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def signing_payload(manifest: dict) -> bytes:
    lines = [
        "v1",
        manifest["tag"],
        manifest["version"],
        manifest["channel"],
        manifest["published_at"],
    ]
    for t in sorted(manifest["targets"], key=lambda x: x["arch"]):
        lines.append(
            ":".join(
                [
                    t["arch"],
                    t["binary"]["name"],
                    t["binary"]["sha256"],
                    t["static_zip"]["name"],
                    t["static_zip"]["sha256"],
                ]
            )
        )
    return ("\n".join(lines) + "\n").encode()


def sign(payload: bytes, key: Path) -> str:
    with tempfile.NamedTemporaryFile(delete=False) as f:
        f.write(payload)
        payload_path = f.name
    try:
        out = subprocess.run(
            [
                "openssl",
                "pkeyutl",
                "-sign",
                "-rawin",
                "-inkey",
                str(key),
                "-in",
                payload_path,
            ],
            check=True,
            capture_output=True,
        ).stdout
        return base64.b64encode(out).decode()
    finally:
        os.unlink(payload_path)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tag", required=True)
    ap.add_argument("--output", default="output")
    ap.add_argument("--key", required=True, help="Ed25519 私钥 PEM")
    ap.add_argument("--repo", default="yunyu697/ostium")
    ap.add_argument("--notes", default="")
    ap.add_argument("--published-at", default="")
    ap.add_argument("--arches", default=",".join(ARCHES))
    args = ap.parse_args()

    out = Path(args.output)
    tag = args.tag if args.tag.startswith("v") else f"v{args.tag}"
    version = tag[1:]
    channel = "beta" if ("-" in version or "beta" in version.lower() or "rc" in version.lower()) else "stable"
    published = args.published_at or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    static = out / "static.zip"
    if not static.is_file():
        print("缺少 output/static.zip", file=sys.stderr)
        return 1

    targets = []
    for arch in [a.strip() for a in args.arches.split(",") if a.strip()]:
        binary = out / f"ostium-webserver-{arch}"
        if not binary.is_file():
            print(f"缺少 {binary}", file=sys.stderr)
            return 1
        targets.append(
            {
                "arch": arch,
                "binary": {
                    "name": binary.name,
                    "url": f"https://github.com/{args.repo}/releases/download/{tag}/{binary.name}",
                    "size": binary.stat().st_size,
                    "sha256": sha256(binary),
                },
                "static_zip": {
                    "name": static.name,
                    "url": f"https://github.com/{args.repo}/releases/download/{tag}/{static.name}",
                    "size": static.stat().st_size,
                    "sha256": sha256(static),
                },
            }
        )

    manifest = {
        "schema": 1,
        "tag": tag,
        "version": version,
        "channel": channel,
        "published_at": published,
        "notes": args.notes or f"Ostium {version}",
        "targets": targets,
    }
    manifest["signature"] = sign(signing_payload(manifest), Path(args.key))

    dest = out / "ostium-update.json"
    dest.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {dest} ({channel}, {version})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
