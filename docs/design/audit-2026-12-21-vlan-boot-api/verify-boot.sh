#!/usr/bin/env bash
# boot 开关专项：br-lan true -> false -> true，核对接口表读回与持久化配置
set -uo pipefail
B=https://127.0.0.1
TOK=$(curl -sk -X POST "$B/api/auth/login" -H 'Content-Type: application/json' -d '{"username":"root","password":"root"}' | python3 -c 'import sys,json;print(json.load(sys.stdin)["data"]["token"])')
AUTH="Authorization: Bearer $TOK"
dump() { curl -sk -H "$AUTH" "$B/api/v1/interfaces/all" -o /tmp/if.json; python3 /tmp/iflist.py; }
show() { dump | grep -F "br-lan|" | sed 's/^/    /'; }

echo "== 原始 =="; show
echo "== POST /api/v1/interfaces/br-lan/boot/false =="
curl -sk -o /tmp/f1.json -w '  HTTP %{http_code}  ' -X POST -H "$AUTH" "$B/api/v1/interfaces/br-lan/boot/false"; cat /tmp/f1.json; echo
show
echo "== 磁盘上的持久化值 =="
python3 - <<'PY'
import json, glob, os
for p in glob.glob('/var/lib/ostium/**/*.json', recursive=True) + glob.glob('/etc/ostium/**/*.json', recursive=True):
    if 'iface' in os.path.basename(p).lower() or 'interface' in p.lower():
        try:
            s = open(p).read()
        except Exception:
            continue
        if 'br-lan' in s:
            print('  ', p)
            print('   ', s[:300].replace('\n', ' '))
PY
echo "== POST /api/v1/interfaces/br-lan/boot/true（复位） =="
curl -sk -o /tmp/f2.json -w '  HTTP %{http_code}  ' -X POST -H "$AUTH" "$B/api/v1/interfaces/br-lan/boot/true"; cat /tmp/f2.json; echo
show
echo "== 收尾：接口总表 =="
dump | sed 's/^/  /'
