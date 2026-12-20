#!/bin/bash
set -e
ip link set ens19 nomaster
ip addr add 10.0.0.221/24 dev ens19 2>/dev/null || true
ip link set ens19 up
ip route add 10.0.0.221/32 dev ens19 2>/dev/null || true
ip -4 addr show ens19
ip -4 route show default
TOKEN=$(curl -sk -X POST https://127.0.0.1/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"root","password":"root"}' \
  | python3 -c 'import sys,json;print(json.load(sys.stdin)["data"]["token"])')
printf '%s' "$TOKEN" > /root/.ostium/g2-token
chmod 600 /root/.ostium/g2-token
echo "token-length=${#TOKEN}"
curl -sk -H "Authorization: Bearer $TOKEN" https://127.0.0.1/api/v1/wan-links
