#!/usr/bin/env python3
"""D3 acceptance: six rule-chain paths, zero wrong verdicts, read-only trace.

Creates the same six fixtures as D1, runs every query twice, compares the two
responses, and snapshots the four mutable config lists around every trace call.
Fixtures are named d3- and removed in finally; the pre-fixture baseline is
compared with the post-cleanup state.
"""
import json
import os
import ssl
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

BASE = os.environ.get("D3_BASE", "https://100.64.18.19")
EVIDENCE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/tmp/d3-evidence.json")

ctx = ssl.create_default_context()
ctx.check_hostname = False
ctx.verify_mode = ssl.CERT_NONE
TOKEN = None

STATE_PATHS = {
    "flows": "/api/v1/flow/rules",
    "blacklists": "/api/v1/firewall/blacklists",
    "static_nat": "/api/v1/nat/static_mappings/v4",
    "dns_rules": "/api/v1/dns/rules",
}
VOLATILE = {"checked_at", "timestamp", "generated_at", "duration_ms", "elapsed_ms"}


def call(method, path, body=None, expect=200):
    data = json.dumps(body).encode() if body is not None else None
    last = None
    raw = ""
    status = 0
    for attempt in range(3):
        req = urllib.request.Request(BASE + path, data=data, method=method)
        req.add_header("Content-Type", "application/json")
        if TOKEN:
            req.add_header("Authorization", "Bearer " + TOKEN)
        try:
            with urllib.request.urlopen(req, context=ctx, timeout=30) as resp:
                raw = resp.read().decode()
                status = resp.status
            break
        except urllib.error.HTTPError as e:
            raw = e.read().decode()
            status = e.code
            break
        except (urllib.error.URLError, TimeoutError, ConnectionError, OSError) as e:
            last = e
            if attempt < 2:
                time.sleep(2)
                continue
            raise
    try:
        parsed = json.loads(raw) if raw else None
    except json.JSONDecodeError:
        parsed = raw
    if status != expect:
        raise RuntimeError(f"{method} {path} -> {status}: {raw[:500]} last={last}")
    return parsed


def unwrap(resp):
    if isinstance(resp, dict) and "data" in resp:
        return resp["data"]
    return resp


def canonical(value):
    if isinstance(value, dict):
        return {k: canonical(v) for k, v in value.items() if k not in VOLATILE}
    if isinstance(value, list):
        return [canonical(v) for v in value]
    return value


def state_snapshot():
    return {name: canonical(unwrap(call("GET", path)) or [])
            for name, path in STATE_PATHS.items()}


def sweep(prefix):
    removed = []
    for path in STATE_PATHS.values():
        for item in unwrap(call("GET", path)) or []:
            name = item.get("name") or ""
            if name.startswith(prefix):
                call("DELETE", f"{path}/{item['id']}")
                removed.append({"path": path, "id": item["id"], "name": name})
    return removed


def main():
    global TOKEN
    login = call("POST", "/api/auth/login", {"username": "root", "password": "root"})
    TOKEN = unwrap(login)["token"]

    version = call("GET", "/api/version")
    sweep("d3-")  # remove stale fixtures from an interrupted run before baseline
    baseline = state_snapshot()

    links = unwrap(call("GET", "/api/v1/services/wan-links")) or []
    wan = next((l for l in links if (l.get("attach_iface_name") or l.get("iface_name")
                                     or l.get("iface")) == "ens18"), None)
    if wan is None and links:
        wan = links[0]
    mihomo = next((l for l in links if "mihomo" in (l.get("attach_iface_name")
                                                    or l.get("iface_name") or l.get("iface") or "")), None)
    if not wan:
        raise RuntimeError("no WAN link available")
    wan_id = wan.get("id")
    ens18_iface = (wan.get("attach_iface_name") or wan.get("iface_name")
                   or wan.get("iface") or wan.get("name"))

    def ipv4_of(item):
        obj = item.get("ipv4") or {}
        return obj.get("ip") if isinstance(obj, dict) else obj

    devices = unwrap(call("GET", "/api/v1/services/lan_devices")) or []
    dev = next((d for d in devices if ipv4_of(d) == "192.168.5.35"), None)
    if dev is None and devices:
        dev = devices[0]
    mac = dev.get("mac")
    src_ip = ipv4_of(dev)

    upstreams = unwrap(call("GET", "/api/v1/dns/upstreams")) or []
    upstream_id = upstreams[0].get("id") if upstreams else "00000000-0000-0000-0000-000000000000"

    created = {"flows": [], "blacklists": [], "nats": [], "dns": []}

    def create_flow(name, rules, target_link):
        body = {
            "enable": True,
            "flow_id": 0,
            "flow_match_rules": rules,
            "flow_targets": [{"target": {"t": "interface", "link_id": target_link}, "weight": 1}],
            "name": name,
            "remark": "D3 只读解析器验收临时夹具，验收后删除",
        }
        resp = unwrap(call("POST", "/api/v1/flow/rules", body))
        created["flows"].append({"id": resp["id"], "flow_id": resp["flow_id"], "name": name})
        return resp

    def trace(name, body, expect_verdict, expect_flow_status, expect_flow_name, expect_egress,
              expect_blocked_by=None, expect_nat=None, expect_dns=None,
              expect_egress_contains=None):
        first = unwrap(call("POST", "/api/v1/services/routing/trace/rule_chain", body))
        second = unwrap(call("POST", "/api/v1/services/routing/trace/rule_chain", body))
        stages = {s["stage"]: s for s in first["stages"]}
        final = first["final_verdict"]
        ok = (
            final["verdict"] == expect_verdict
            and stages["flow"]["status"] == expect_flow_status
            and (expect_flow_name is None or stages["flow"].get("rule_name") == expect_flow_name)
            and (expect_egress is None or final.get("egress") == expect_egress)
            and (expect_egress_contains is None
                 or expect_egress_contains in (final.get("egress") or ""))
            and (expect_blocked_by is None or final.get("blocked_by") == expect_blocked_by)
            and (expect_nat is None or stages["nat"]["status"] == expect_nat)
            and (expect_dns is None or stages["dns"]["status"] == expect_dns)
        )
        return {
            "name": name,
            "ok": ok,
            "query": body,
            "final": final,
            "stages": first["stages"],
            "hints": first.get("hints", []),
            "unknown_reasons": final.get("unknown_reasons", []),
            "read_only": True,
            "deterministic": canonical(first) == canonical(second),
        }

    try:
        f_mac = create_flow("d3-mac-direct", [{"qos": None, "mode": {"t": "mac", "mac_addr": mac}}], wan_id)
        f_ip = create_flow(
            "d3-ip-direct",
            [{"qos": None, "mode": {"t": "ip", "ip": src_ip, "prefix_len": 24}}],
            wan_id,
        )

        black = unwrap(call("POST", "/api/v1/firewall/blacklists", {
            "name": "d3-blacklist",
            "enable": True,
            "source": [{"t": "config", "ip": "203.0.113.0", "prefix": 24}],
            "remark": "D3 验收临时黑名单",
            "expires_at": None,
        }))
        created["blacklists"].append(black["id"])

        nat_open = unwrap(call("POST", "/api/v1/nat/static_mappings/v4", {
            "name": "d3-nat-open",
            "enable": True,
            "remark": "D3 验收临时映射",
            "wan_link_id": wan_id,
            "mapping_pair_ports": [{"wan_port": 18080, "lan_port": 80}],
            "lan_target": {"t": "address", "ipv4": src_ip},
            "l4_protocols": [6],
            "source_cidr": None,
        }))
        created["nats"].append(nat_open["id"])

        nat_restricted = unwrap(call("POST", "/api/v1/nat/static_mappings/v4", {
            "name": "d3-nat-restricted",
            "enable": True,
            "remark": "D3 验收临时映射",
            "wan_link_id": wan_id,
            "mapping_pair_ports": [{"wan_port": 18081, "lan_port": 81}],
            "lan_target": {"t": "address", "ipv4": src_ip},
            "l4_protocols": [6],
            "source_cidr": "198.51.100.0/24",
        }))
        created["nats"].append(nat_restricted["id"])

        dns_rule = unwrap(call("POST", "/api/v1/dns/rules", {
            "name": "d3-domain-proxy",
            "index": 0,
            "enable": True,
            "filter": "unfilter",
            "upstream_id": upstream_id,
            "mark": {"action": {"t": "redirect"}, "allow_reuse_port": False, "flow_id": 0},
            "source": [{"t": "config", "match_type": "full", "value": "d1-trace.example"}],
            "flow_id": 0,
        }))
        created["dns"].append(dns_rule["id"])

        state_before = state_snapshot()
        results = [
            trace(
                "1-MAC-Flow-to-WAN",
                {"src_mac": mac, "dst_ipv4": "1.1.1.1", "protocol": "tcp", "dst_port": 443},
                "allow", "matched", f_mac["name"], ens18_iface,
            ),
            trace(
                "2-IP-prefix-beats-MAC",
                {"src_mac": mac, "src_ipv4": src_ip, "dst_ipv4": "1.1.1.1", "protocol": "tcp", "dst_port": 443},
                "allow", "matched", f_ip["name"], ens18_iface,
            ),
            trace(
                "3-blacklist-blocks",
                {"src_mac": mac, "src_ipv4": src_ip, "dst_ipv4": "203.0.113.9", "protocol": "tcp", "dst_port": 443},
                "block", "matched", f_ip["name"], None, "firewall.blacklist", "skipped", "skipped",
            ),
            trace(
                "4-inbound-NAT-hit",
                {"direction": "wan_to_lan", "src_ipv4": "198.51.100.10", "dst_ipv4": "10.0.0.220",
                 "dst_port": 18080, "protocol": "tcp", "wan_link_id": wan_id},
                "local", "skipped", None, None, None, "matched", "skipped",
            ),
            trace(
                "5-inbound-NAT-source-reject",
                {"direction": "wan_to_lan", "src_ipv4": "203.0.113.50", "dst_ipv4": "10.0.0.220",
                 "dst_port": 18081, "protocol": "tcp", "wan_link_id": wan_id},
                "block", "skipped", None, None, None, "matched", "skipped",
            ),
            trace(
                "6-domain-DNS-redirect",
                {"src_mac": mac, "src_ipv4": src_ip, "dst_ipv4": "1.1.1.1", "dst_domain": "d1-trace.example",
                 "protocol": "tcp", "dst_port": 443},
                "proxy", "matched", f_ip["name"], None, None, None, "matched",
                expect_egress_contains="mihomo-tun",
            ),
        ]

        state_after = state_snapshot()
        read_only_all = state_before == state_after
        for r in results:
            r["read_only"] = read_only_all
        wrong = [r["name"] for r in results if not r["ok"]]
        read_only_fail = [r["name"] for r in results if not r["read_only"]]
        nondeterministic = [r["name"] for r in results if not r["deterministic"]]
        out = {
            "version": version,
            "base": BASE,
            "links": {
                "wan": {k: wan.get(k) for k in ("id", "name", "attach_iface_name", "kind")},
                "mihomo": {k: (mihomo or {}).get(k) for k in ("id", "name", "attach_iface_name")},
            },
            "device": {"mac": mac, "ipv4": src_ip, "id": dev.get("id")},
            "fixtures": created,
            "results": results,
            "wrong_count": len(wrong),
            "wrong": wrong,
            "trace_calls": len(results) * 2,
            "read_only_all": read_only_all,
            "read_only_fail": read_only_fail,
            "nondeterministic": nondeterministic,
            "all_ok": len(results) == 6 and not wrong and not read_only_fail and not nondeterministic,
        }
    finally:
        for fid in created["flows"]:
            try:
                call("DELETE", f"/api/v1/flow/rules/{fid['id']}")
            except Exception as e:
                print("cleanup flow failed", fid, e, file=sys.stderr)
        for bid in created["blacklists"]:
            try:
                call("DELETE", f"/api/v1/firewall/blacklists/{bid}")
            except Exception as e:
                print("cleanup blacklist failed", bid, e, file=sys.stderr)
        for nid in created["nats"]:
            try:
                call("DELETE", f"/api/v1/nat/static_mappings/v4/{nid}")
            except Exception as e:
                print("cleanup nat failed", nid, e, file=sys.stderr)
        for did in created["dns"]:
            try:
                call("DELETE", f"/api/v1/dns/rules/{did}")
            except Exception as e:
                print("cleanup dns failed", did, e, file=sys.stderr)
        try:
            swept = sweep("d3-")
        except Exception as e:
            swept = []
            print("cleanup sweep failed", e, file=sys.stderr)
        try:
            restored = state_snapshot() == baseline
        except Exception as e:
            restored = False
            print("post-cleanup snapshot failed", e, file=sys.stderr)

    out["cleanup_restored"] = restored
    out["cleanup_swept"] = swept
    out["all_ok"] = out["all_ok"] and restored
    EVIDENCE.parent.mkdir(parents=True, exist_ok=True)
    EVIDENCE.write_text(json.dumps(out, ensure_ascii=False, indent=2))
    print(json.dumps({
        "all_ok": out["all_ok"],
        "wrong_count": out["wrong_count"],
        "read_only_fail": out["read_only_fail"],
        "nondeterministic": out["nondeterministic"],
        "cleanup_restored": out["cleanup_restored"],
        "results": [
            {"name": r["name"], "ok": r["ok"], "read_only": r["read_only"],
             "deterministic": r["deterministic"], "final": r["final"],
             "flow": next(s for s in r["stages"] if s["stage"] == "flow"),
             "nat": next(s for s in r["stages"] if s["stage"] == "nat"),
             "dns": next(s for s in r["stages"] if s["stage"] == "dns"),
             "unknown": r["unknown_reasons"]} for r in out["results"]],
    }, ensure_ascii=False, indent=2))
    if not out["all_ok"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
