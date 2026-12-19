#!/usr/bin/env python3
"""D1 acceptance: build fixtures on 220, query six known paths, compare with hand math, clean up."""
import json
import os
import ssl
import sys
import time
import urllib.request
from pathlib import Path

BASE = os.environ.get("D1_BASE", "https://100.64.18.19")
# Same 220 box, management over its tailnet address: applying Flow/NAT
# fixtures can briefly disrupt ens18 inbound TCP, so keep the control plane
# off the data plane under test. Set D1_BASE=https://10.0.0.220 when tailnet is
# unavailable and the direct management path is known to be outside the fixtures.
EVIDENCE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/tmp/d1-evidence.json")

ctx = ssl.create_default_context()
ctx.check_hostname = False
ctx.verify_mode = ssl.CERT_NONE

TOKEN = None


def call(method, path, body=None, expect=200):
    data = json.dumps(body).encode() if body is not None else None
    last = None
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
        raise RuntimeError(f"{method} {path} -> {status}: {raw[:500]}")
    return parsed


def unwrap(resp):
    if isinstance(resp, dict) and "data" in resp:
        return resp["data"]
    return resp


def main():
    global TOKEN
    login = call("POST", "/api/auth/login", {"username": "root", "password": "root"})
    TOKEN = unwrap(login)["token"]

    version = call("GET", "/api/version")
    links = unwrap(call("GET", "/api/v1/services/wan-links")) or []
    by_iface = {}
    for link in links:
        iface = link.get("iface_name") or link.get("iface") or ""
        by_iface[iface] = link
    wan = None
    for link in links:
        if (link.get("iface_name") or link.get("iface")) == "ens18":
            wan = link
    if wan is None and links:
        wan = links[0]
    mihomo = None
    for link in links:
        if "mihomo" in (link.get("iface_name") or link.get("iface") or ""):
            mihomo = link
    if not wan:
        raise RuntimeError("no WAN link available")

    wan_id = wan.get("id")
    ens18_iface = wan.get("iface_name") or wan.get("iface")
    mihomo_id = (mihomo or {}).get("id")
    mihomo_iface = (mihomo or {}).get("iface_name") or (mihomo or {}).get("iface")

    devices = unwrap(call("GET", "/api/v1/services/lan_devices")) or []
    dev = None
    for d in devices:
        ipv4_obj = d.get("ipv4") or {}
        ip = ipv4_obj.get("ip") if isinstance(ipv4_obj, dict) else ipv4_obj
        if ip == "192.168.5.35":
            dev = d
    if dev is None and devices:
        dev = devices[0]
    mac = dev.get("mac")
    ipv4_obj = dev.get("ipv4") or {}
    src_ip = ipv4_obj.get("ip") if isinstance(ipv4_obj, dict) else ipv4_obj

    upstreams = unwrap(call("GET", "/api/v1/dns/upstreams")) or []
    upstream_id = upstreams[0].get("id") if upstreams else "00000000-0000-0000-0000-000000000000"

    created = {"flows": [], "blacklists": [], "nats": [], "dns": []}

    def create_flow(name, rules, target_link, flow_id=0):
        body = {
            "enable": True,
            "flow_id": flow_id,
            "flow_match_rules": rules,
            "flow_targets": [{"target": {"t": "interface", "link_id": target_link}, "weight": 1}],
            "name": name,
            "remark": "D1 只读解析器验收临时夹具，验收后删除",
        }
        resp = unwrap(call("POST", "/api/v1/flow/rules", body))
        created["flows"].append({"id": resp["id"], "flow_id": resp["flow_id"], "name": name})
        return resp

    try:
        # F1: MAC only -> WAN direct.
        f1 = create_flow("d1-mac-direct", [{"qos": None, "mode": {"t": "mac", "mac_addr": mac}}], wan_id)
        # F2: IP /24 -> proxy; IP must beat MAC and use its own target.
        f3 = create_flow(
            "d1-ip-proxy",
            [{"qos": None, "mode": {"t": "ip", "ip": src_ip, "prefix_len": 24}}],
            wan_id,
        )

        # C: blacklist destination.
        black = unwrap(call("POST", "/api/v1/firewall/blacklists", {
            "name": "d1-blacklist",
            "enable": True,
            "source": [{"t": "config", "ip": "203.0.113.0", "prefix": 24}],
            "remark": "D1 验收临时黑名单",
            "expires_at": None,
        }))
        created["blacklists"].append(black["id"])

        # D/E: inbound static NAT. 18080 open source, 18081 restricted source.
        nat_open = unwrap(call("POST", "/api/v1/nat/static_mappings/v4", {
            "name": "d1-nat-open",
            "enable": True,
            "remark": "D1 验收临时映射",
            "wan_link_id": wan_id,
            "mapping_pair_ports": [{"wan_port": 18080, "lan_port": 80}],
            "lan_target": {"t": "address", "ipv4": src_ip},
            "l4_protocols": [6],
            "source_cidr": None,
        }))
        created["nats"].append(nat_open["id"])
        nat_restricted = unwrap(call("POST", "/api/v1/nat/static_mappings/v4", {
            "name": "d1-nat-restricted",
            "enable": True,
            "remark": "D1 验收临时映射",
            "wan_link_id": wan_id,
            "mapping_pair_ports": [{"wan_port": 18081, "lan_port": 81}],
            "lan_target": {"t": "address", "ipv4": src_ip},
            "l4_protocols": [6],
            "source_cidr": "198.51.100.0/24",
        }))
        created["nats"].append(nat_restricted["id"])

        # F: domain DNS rule -> redirect to the proxy flow.
        rule = unwrap(call("POST", "/api/v1/dns/rules", {
            "name": "d1-domain-proxy",
            "index": 0,
            "enable": True,
            "filter": "unfilter",
            "upstream_id": upstream_id,
            "mark": {"action": {"t": "redirect"}, "allow_reuse_port": False, "flow_id": 0},
            "source": [{"t": "config", "match_type": "full", "value": "d1-trace.example"}],
            "flow_id": 0,
        }))
        created["dns"].append(rule["id"])

        def trace(name, body, expect_verdict, expect_flow_status, expect_flow_name, expect_egress,
                  expect_blocked_by=None, expect_nat=None, expect_dns=None,
                  expect_egress_contains=None):
            resp = call("POST", "/api/v1/services/routing/trace/rule_chain", body)
            data = unwrap(resp)
            stages = {s["stage"]: s for s in data["stages"]}
            final = data["final_verdict"]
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
            return {"name": name, "ok": ok, "query": body, "final": final,
                    "stages": data["stages"], "hints": data.get("hints",
                    []), "unknown_reasons": final.get("unknown_reasons", [])}

        results = []
        # 1: MAC-only query (IP unknown) -> WAN direct.
        results.append(trace(
            "1-MAC-Flow-to-WAN",
            {"src_mac": mac, "dst_ipv4": "1.1.1.1", "protocol": "tcp", "dst_port": 443},
            "allow", "matched", f1["name"], ens18_iface,
        ))
        # 2: IP /24 flow beats MAC and lands on WAN.
        results.append(trace(
            "2-IP-prefix-beats-MAC",
            {"src_mac": mac, "src_ipv4": src_ip, "dst_ipv4": "1.1.1.1", "protocol": "tcp", "dst_port": 443},
            "allow", "matched", f3["name"], ens18_iface,
        ))
        # 3: blacklisted destination; Flow is still IP rule, then blacklist blocks.
        results.append(trace(
            "3-blacklist-blocks",
            {"src_mac": mac, "src_ipv4": src_ip, "dst_ipv4": "203.0.113.9", "protocol": "tcp", "dst_port": 443},
            "block", "matched", f3["name"], None, "firewall.blacklist", "skipped", "skipped",
        ))
        # 4: inbound NAT hit, any source.
        results.append(trace(
            "4-inbound-NAT-hit",
            {"direction": "wan_to_lan", "src_ipv4": "198.51.100.10", "dst_ipv4": "10.0.0.220",
             "dst_port": 18080, "protocol": "tcp", "wan_link_id": wan_id},
            "local", "skipped", None, None, None, "matched", "skipped",
        ))
        # 5: inbound NAT hit but source CIDR rejects.
        results.append(trace(
            "5-inbound-NAT-source-reject",
            {"direction": "wan_to_lan", "src_ipv4": "203.0.113.50", "dst_ipv4": "10.0.0.220",
             "dst_port": 18081, "protocol": "tcp", "wan_link_id": wan_id},
            "block", "skipped", None, None, None, "matched", "skipped",
        ))
        # 6: DNS domain rule redirects to proxy flow.
        results.append(trace(
            "6-domain-DNS-redirect",
            {"src_mac": mac, "src_ipv4": src_ip, "dst_ipv4": "1.1.1.1", "dst_domain": "d1-trace.example",
             "protocol": "tcp", "dst_port": 443},
            "proxy", "matched", f3["name"], None, None, None, "matched",
            expect_egress_contains="mihomo-tun",
        ))

        out = {
            "version": version,
            "links": {"wan": {k: wan.get(k) for k in ("id", "iface_name", "iface")},
                      "mihomo": {k: (mihomo or {}).get(k) for k in ("id", "iface_name", "iface")},
                      "all": links},
            "device": {"mac": mac, "ipv4": src_ip, "id": dev.get("id")},
            "fixtures": {**created, "dns_upstream_id": upstream_id,
                         "blacklist_id": created["blacklists"][0]},
            "results": results,
            "all_ok": all(r["ok"] for r in results),
        }
        EVIDENCE.parent.mkdir(parents=True, exist_ok=True)
        EVIDENCE.write_text(json.dumps(out, ensure_ascii=False, indent=2))
        print(json.dumps({"all_ok": out["all_ok"], "results": [
            {"name": r["name"], "ok": r["ok"], "final": r["final"],
             "flow": next(s for s in r["stages"] if s["stage"] == "flow"),
             "nat": next(s for s in r["stages"] if s["stage"] == "nat"),
             "dns": next(s for s in r["stages"] if s["stage"] == "dns"),
             "unknown": r["unknown_reasons"]} for r in results]}, ensure_ascii=False, indent=2))
        if not out["all_ok"]:
            sys.exit(1)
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

        # Sweep by fixture name so a POST whose response was lost cannot leave
        # duplicates behind.
        for path, prefix in (
            ("/api/v1/flow/rules", "d1-"),
            ("/api/v1/firewall/blacklists", "d1-"),
            ("/api/v1/nat/static_mappings/v4", "d1-"),
            ("/api/v1/dns/rules", "d1-"),
        ):
            try:
                for item in unwrap(call("GET", path)) or []:
                    name = item.get("name") or ""
                    if name.startswith(prefix):
                        call("DELETE", f"{path}/{item['id']}")
                        print("cleanup swept", path, item["id"], name, file=sys.stderr)
            except Exception as e:
                print("cleanup sweep failed", path, e, file=sys.stderr)


if __name__ == "__main__":
    main()
