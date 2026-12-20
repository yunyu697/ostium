#!/usr/bin/env python3
"""G2 220 单链路验收：策略启用、校验 400、故障判定、恢复。

没有第二上行，也没有可用的受控备线（PVE 禁写），因此本脚本只覆盖
primary-only 的状态机与事件，不覆盖 failover/failback/sticky。
"""
import json
import os
import socket
import ssl
import subprocess
import time
import urllib.error
import urllib.request

BASE = "https://127.0.0.1"
OUT = "/root/.ostium/g2-single"
CTX = ssl._create_unverified_context()
TOKEN = None
HOLD = None
RULE = ["iptables", "-I", "OUTPUT", "-o", "ens18", "-p", "icmp",
        "--icmp-type", "echo-request", "-d", "1.1.1.1", "-j", "DROP"]


def log(msg):
    print(time.strftime("%H:%M:%S"), msg, flush=True)


def call(method, path, body=None, token=None):
    data = None
    headers = {"Content-Type": "application/json"}
    if body is not None:
        data = json.dumps(body).encode()
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(BASE + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, context=CTX, timeout=60) as resp:
            return resp.status, json.loads(resp.read().decode())
    except urllib.error.HTTPError as exc:
        try:
            payload = json.loads(exc.read().decode())
        except Exception:
            payload = {"raw": str(exc)}
        return exc.code, payload


def api(method, path, body=None):
    return call(method, path, body, TOKEN)[1]


def snapshot():
    return api("GET", "/api/v1/system/wan-failover").get("data", {})


def save(name, value=None):
    value = snapshot() if value is None else value
    with open(os.path.join(OUT, name), "w") as handle:
        json.dump(value, handle, ensure_ascii=False, indent=2, sort_keys=True)
    return value


def routes():
    return subprocess.run(["ip", "-4", "route", "show", "default"],
                          capture_output=True, text=True, check=False).stdout.strip()


def set_policy(primary, standby, enabled=True, failure=1, recovery=1, host="1.1.1.1"):
    body = {
        "enabled": enabled,
        "primary_link_id": primary,
        "standby_link_ids": standby,
        "check_interval_secs": 5,
        "failure_rounds": failure,
        "recovery_rounds": recovery,
        "failback_hold_secs": 30,
        "sticky_idle_secs": 60,
        "max_loss_pct": 40.0,
        "max_rtt_ms": 0.0,
        "probe_host": host,
    }
    return call("PUT", "/api/v1/system/wan-failover", body, TOKEN)


def wait_state(predicate, timeout, label):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        last = snapshot()
        if predicate(last):
            log(f"{label}: state={last.get('state')} active={last.get('active_link_id')}")
            return last
        time.sleep(2)
    log(f"{label}: timeout state={None if last is None else last.get('state')} "
        f"reason={None if last is None else last.get('state_reason')}")
    return last


def drop_rule():
    return subprocess.run(RULE, capture_output=True, text=True, check=False).returncode


def undrop_rule():
    subprocess.run(["iptables", "-D", "OUTPUT", "-o", "ens18", "-p", "icmp",
                    "--icmp-type", "echo-request", "-d", "1.1.1.1", "-j", "DROP"],
                   capture_output=True, text=True, check=False)


def main():
    global TOKEN, HOLD
    os.makedirs(OUT, exist_ok=True)
    try:
        code, payload = call("POST", "/api/auth/login", {"username": "root", "password": "root"})
        TOKEN = payload["data"]["token"]
        version = call("GET", "/api/version")[1]
        json.dump(version, open(os.path.join(OUT, "version.json"), "w"), indent=2)
        log(f"version {version.get('version')} git={version.get('git')}")

        links = api("GET", "/api/v1/services/wan-links")["data"]
        primary = next(item for item in links if item["attach_iface_name"] == "ens18")["id"]
        log(f"primary={primary} links={len(links)}")

        checks = {}
        code, body = set_policy(None, [])
        checks["missing_primary"] = {"status": code, "body": body}
        code, body = set_policy(primary, [primary])
        checks["duplicate_standby"] = {"status": code, "body": body}
        code, body = set_policy(primary, [], host="bad host/")
        checks["invalid_host"] = {"status": code, "body": body}
        json.dump(checks, open(os.path.join(OUT, "validation.json"), "w"),
                  ensure_ascii=False, indent=2)
        log(f"validation statuses={ {k: v['status'] for k, v in checks.items()} }")

        before_route = routes()
        code, body = set_policy(primary, [])
        log(f"primary-only PUT status={code}")
        normal = wait_state(lambda s: s.get("state") == "normal", 30, "primary-only")
        save("primary-only.json", normal)
        after_route = routes()
        open(os.path.join(OUT, "primary-only-routes.txt"), "w").write(
            f"before:\n{before_route}\nafter:\n{after_route}\n")

        try:
            HOLD = socket.create_connection(("1.1.1.1", 443), timeout=4)
            HOLD.settimeout(None)
            log("hold TCP established 1.1.1.1:443")
        except Exception as exc:
            log(f"hold TCP failed: {exc}")

        rc = drop_rule()
        log(f"drop rule rc={rc}")
        cut = wait_state(lambda s: s.get("state") in ("both_down", "degraded"), 45, "cut")
        save("cut.json", cut)
        open(os.path.join(OUT, "route-cut.txt"), "w").write(routes() + "\n")

        undrop_rule()
        log("drop rule removed")
        final = wait_state(lambda s: s.get("state") == "normal", 60, "recover")
        save("final.json", final)
        open(os.path.join(OUT, "route-final.txt"), "w").write(routes() + "\n")
        log(f"events={[e.get('event_type') for e in final.get('events', [])]}")
        save("enabled-final.json")
        log("single-link acceptance done; policy left enabled for UI capture")
    finally:
        undrop_rule()
        if HOLD is not None:
            try:
                HOLD.close()
            except Exception:
                pass


if __name__ == "__main__":
    main()
