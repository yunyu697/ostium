#!/bin/bash
set -e
TOKEN=$(cat /root/.ostium/g2-token)
AUTH="Authorization: Bearer $TOKEN"
cat > /tmp/g2-link.json <<'JSON'
{
  "name": "g2-standby",
  "attach_iface_name": "ens19",
  "link_chain_id": 2,
  "kind": {"t": "ethernet"},
  "v4": {
    "enable": true,
    "model": {
      "t": "static",
      "ipv4": "10.0.0.221",
      "ipv4_mask": 24,
      "ipv6": null,
      "ipv6_prefix_len": null,
      "ipv6_default_router": false,
      "ipv6_default_router_ip": null,
      "default_router": true,
      "default_router_ip": "10.0.0.221"
    }
  },
  "pd": {"enable": false, "mac": "00:00:00:00:00:00", "expected_pd_len": 60},
  "nat": {
    "enable": false,
    "tcp_range": {"start": 32768, "end": 65535},
    "udp_range": {"start": 32768, "end": 65535},
    "icmp_in_range": {"start": 32768, "end": 65535}
  },
  "firewall": {"enable": false},
  "mss": {"enable": false, "clamp_size": 1492},
  "health_check": {
    "enable": false,
    "probe": {"t": "icmp", "targets": [], "probe_gateway": false},
    "interval_secs": 10,
    "timeout_ms": 1000,
    "failure_threshold": 3,
    "recovery_threshold": 3,
    "reliability": 1
  }
}
JSON
echo '--- create standby'
curl -sk -X POST -H "$AUTH" -H 'Content-Type: application/json' \
  --data-binary @/tmp/g2-link.json \
  https://127.0.0.1/api/v1/services/wan-links
echo
echo '--- links after'
curl -sk -H "$AUTH" https://127.0.0.1/api/v1/services/wan-links
echo
echo '--- kernel default after create'
ip -4 route show default
