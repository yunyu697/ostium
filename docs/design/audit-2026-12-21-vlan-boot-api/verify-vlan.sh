#!/usr/bin/env bash
# 26.8.11 真机验证：/vlan（建+删+幂等）与 /{iface}/boot/{status} 三个接口的真实行为
set -uo pipefail
B=https://127.0.0.1
TMPVLAN=""
PARENT=""
ORIG_BOOT=""
say() { printf '%s\n' "$*"; }

TOK=$(curl -sk -X POST "$B/api/auth/login" -H 'Content-Type: application/json' \
      -d '{"username":"root","password":"root"}' \
      | python3 -c 'import sys,json;print(json.load(sys.stdin)["data"]["token"])')
[ -n "${TOK:-}" ] || { say "FATAL: 拿不到 token"; exit 1; }
AUTH="Authorization: Bearer $TOK"

dump() { curl -sk -H "$AUTH" "$B/api/v1/interfaces/all" -o /tmp/if.json; }
list() { dump; python3 /tmp/iflist.py; }

restore() {
  if [ -n "$TMPVLAN" ]; then
    curl -sk -o /dev/null -X DELETE -H "$AUTH" "$B/api/v1/interfaces/vlan/$TMPVLAN"
    say "[restore] 删除临时 VLAN $TMPVLAN"
  fi
  if [ -n "$PARENT" ] && [ -n "$ORIG_BOOT" ]; then
    curl -sk -o /dev/null -X POST -H "$AUTH" "$B/api/v1/interfaces/$PARENT/boot/$ORIG_BOOT"
    say "[restore] $PARENT boot 复位为 $ORIG_BOOT"
  fi
}
trap restore EXIT

say "== 0. 被管接口现状（name|zone|boot|vlan_parent） =="
list > /tmp/before.txt
sed 's/^/  /' /tmp/before.txt

say ""
say "== 1. 取 LAN 侧父接口 =="
read -r PARENT ORIG_BOOT < <(awk -F'|' '$2=="lan" {print $1, $3; exit}' /tmp/before.txt)
say "  父接口=$PARENT  原 boot=$ORIG_BOOT"
[ -n "$PARENT" ] || { say "FATAL: 没有 zone=lan 的被管接口"; exit 1; }

say ""
say "== 2. POST /api/v1/interfaces/vlan =="
TMPVLAN="$PARENT.4001"
code=$(curl -sk -o /tmp/post.json -w '%{http_code}' -X POST -H "$AUTH" -H 'Content-Type: application/json' \
  -d "{\"name\":\"$TMPVLAN\",\"parent\":\"$PARENT\",\"vlan_id\":4001,\"zone_type\":\"lan\",\"enable_in_boot\":false}" \
  "$B/api/v1/interfaces/vlan")
say "  HTTP $code  响应=$(cat /tmp/post.json)"

say ""
say "== 3. 建后核对 =="
list | grep -F "$TMPVLAN" | sed 's/^/  api:    /' || say "  api:    未出现（异常）"
ip -br link show "$TMPVLAN" 2>&1 | sed 's/^/  kernel: /'

say ""
say "== 4. DELETE /api/v1/interfaces/vlan/$TMPVLAN =="
code=$(curl -sk -o /tmp/del.json -w '%{http_code}' -X DELETE -H "$AUTH" "$B/api/v1/interfaces/vlan/$TMPVLAN")
say "  HTTP $code  响应=$(cat /tmp/del.json)"
TMPVLAN=""
if list | grep -qF "$PARENT.4001"; then say "  api:    仍有残留（异常）"; else say "  api:    已移除（正常）"; fi
if ip -br link show "$PARENT.4001" >/dev/null 2>&1; then say "  kernel: 仍存在（异常）"; else say "  kernel: 已消失（正常）"; fi

say ""
say "== 5. 幂等：再删一次同名 VLAN =="
code=$(curl -sk -o /tmp/del2.json -w '%{http_code}' -X DELETE -H "$AUTH" "$B/api/v1/interfaces/vlan/$PARENT.4001")
say "  HTTP $code  响应=$(cat /tmp/del2.json)"

say ""
say "== 6. boot 翻转 =="
if [ "$ORIG_BOOT" = "true" ]; then FLIP=false; else FLIP=true; fi
code=$(curl -sk -o /tmp/b1.json -w '%{http_code}' -X POST -H "$AUTH" "$B/api/v1/interfaces/$PARENT/boot/$FLIP")
say "  -> $FLIP : HTTP $code  响应=$(cat /tmp/b1.json)"
list | grep -F "$PARENT|" | sed 's/^/  读回: /'
code=$(curl -sk -o /tmp/b2.json -w '%{http_code}' -X POST -H "$AUTH" "$B/api/v1/interfaces/$PARENT/boot/$ORIG_BOOT")
say "  -> $ORIG_BOOT : HTTP $code  响应=$(cat /tmp/b2.json)"
list | grep -F "$PARENT|" | sed 's/^/  读回: /'
ORIG_BOOT=""

say ""
say "== 7. 不存在的接口（应无副作用） =="
code=$(curl -sk -o /tmp/b3.json -w '%{http_code}' -X POST -H "$AUTH" "$B/api/v1/interfaces/NoSuchIface0/boot/false")
say "  POST NoSuchIface0/boot/false : HTTP $code  响应=$(cat /tmp/b3.json)"

say ""
say "== 8. 收尾比对（应与第 0 步逐行一致） =="
list > /tmp/after.txt
if diff -q /tmp/before.txt /tmp/after.txt >/dev/null; then
  say "  一致：$(wc -l < /tmp/after.txt) 个接口，无残留、boot 已复位"
else
  say "  有差异："; diff /tmp/before.txt /tmp/after.txt | sed 's/^/    /'
fi

say ""
say "== 9. 连通性 =="
ip -br addr show "$PARENT" | sed 's/^/  /'
ip route show default | sed 's/^/  /'
curl -sk -o /dev/null -w '  /api/version HTTP %{http_code}\n' "$B/api/version"
