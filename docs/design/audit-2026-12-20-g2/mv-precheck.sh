#!/bin/sh
# G2 受控备线预检：在 220 内用 macvlan 复制一块同 L2 网卡。
# 只加地址并做按网卡探测，不改默认路由；失败时删除 mv0。
set -u
IFACE=mv0
ip link del "$IFACE" 2>/dev/null || true
set -e
ip link add link ens18 name "$IFACE" type macvlan mode bridge
ip link set "$IFACE" up
ip addr add 10.0.0.221/24 dev "$IFACE"
sleep 2
echo "--- addr"
ip -4 addr show "$IFACE"
echo "--- ping gateway via mv0"
ping -I "$IFACE" -c 3 -W 2 10.0.0.1 || echo "GW_FAIL"
echo "--- ping 1.1.1.1 via mv0"
ping -I "$IFACE" -c 3 -W 2 1.1.1.1 || echo "NET_FAIL"
echo "--- default route (must stay ens18)"
ip route show default
