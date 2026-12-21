#!/bin/bash
# 26.8.12 真机复验：命令类接口的失败也要被看见
set -u
H=root@10.0.0.220
export SSHPASS=123456
B="https://10.0.0.220/api"
C="curl -sk -m 15"

TOK=$($C -X POST "$B/auth/login" -H 'Content-Type: application/json' -d '{"username":"root","password":"root"}' | python3 -c 'import sys,json;print(json.load(sys.stdin)["data"]["token"])')
AUTH="Authorization: Bearer $TOK"

echo "== version =="
$C "$B/version" | head -c 200; echo

echo
echo "== 1) 未知接口 boot 写入（26.8.11 曾是 200）=="
$C -o /tmp/b1 -w 'HTTP=%{http_code} ' -X POST "$B/v1/interfaces/NoSuchIface0/boot/false" -H "$AUTH"; cat /tmp/b1; echo

echo "== 2) 空接口名 boot 写入 =="
$C -o /tmp/b2 -w 'HTTP=%{http_code} ' -X POST "$B/v1/interfaces//boot/true" -H "$AUTH"; cat /tmp/b2; echo

echo "== 3) 大写 bool（26.8.11 曾透出框架原文）=="
$C -o /tmp/b3 -w 'HTTP=%{http_code} ' -X POST "$B/v1/interfaces/br-lan/boot/True" -H "$AUTH"; cat /tmp/b3; echo

echo "== 4) 合法 小写 bool 仍应 200 =="
$C -o /tmp/b4 -w 'HTTP=%{http_code} ' -X POST "$B/v1/interfaces/br-lan/boot/true" -H "$AUTH"; cat /tmp/b4; echo

echo "== 5) 未知接口 status 写入 =="
$C -o /tmp/b5 -w 'HTTP=%{http_code} ' -X POST "$B/v1/interfaces/NoSuchIface0/status/false" -H "$AUTH"; cat /tmp/b5; echo

echo
echo "== 6) 状态复位核对 =="
$C "$B/v1/interfaces/all" -H "$AUTH" | python3 -c '
import sys, json
d = json.load(sys.stdin)
for m in d["data"]["managed"]:
    c = m["config"]
    print(f'"'"'{c[\"name\"]:12s} zone={c[\"zone_type\"]:4s} boot={c[\"enable_in_boot\"]}'"'"')
'
